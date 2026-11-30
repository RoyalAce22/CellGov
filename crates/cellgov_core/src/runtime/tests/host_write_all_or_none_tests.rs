//! A host action whose write a register file cannot settle lands no part
//! of itself: an LV2 effect subset, a DMA completion and a shared-view
//! fanout land nothing and stop the run, and a refused placement stops
//! nothing.

use cellgov_dma::{DmaDirection, DmaRequest};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, MemError, PageSize,
    Region, RegisterExpiry, RegisterStore, RegisterWord, StagedWrite, StagingMemory,
};
use cellgov_time::{Budget, GuestTicks, InstructionCost};
use cellgov_trace::{HostWriter, TraceReader, TraceRecord, TracedWakeReason};

use super::*;
use crate::runtime::StepError;

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

/// A real address inside [`WINDOW`], and one beside it.
const INSIDE: u64 = WINDOW.real + 0x100;
const BESIDE: u64 = WINDOW.real + WINDOW.length;

/// The source of the DMA put, outside [`WINDOW`].
const SOURCE: u64 = 0x100;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).expect("in-range test address")
}

/// A rule that takes a store of 1 only: it makes the register word a known
/// 1 and records the generation of [`WINDOW`].
fn record(
    words: &mut [RegisterWord],
    _index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let Some((_, generation)) = dma.window_generation(1, 1, WINDOW.bus_address) else {
        return false;
    };
    if store.value != 1 {
        return false;
    }
    words[0] = RegisterWord::known(1);
    words[1] = RegisterWord::known(generation as u32);
    true
}

/// Settles no change that the record names.
fn refuse(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    !(words[1].value != 0 && ended.contains(&u64::from(words[1].value)))
}

/// Maps [`WINDOW`] in `mem`, declares one register file that settles
/// nothing it records, and records the window with a store of 1.
fn record_window(mem: &mut GuestMemory) {
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .expect("no register file is declared yet");
    mem.declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside every region");
    mem.declare_registers_with_record(
        &[(WORD, RegisterWord::UNKNOWN)],
        1,
        record,
        Some(refuse as RegisterExpiry),
    )
    .expect("an aligned word of the span");
    let mut store = StagingMemory::new();
    store.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(store.drain_into(mem), Ok(1), "the store records the window");
}

/// A runtime whose space 0 maps one region over [`WINDOW`] and holds a
/// register file that settles no write into the recorded window.
fn recorded() -> Runtime {
    let mut mem = GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)])
        .expect("one region");
    mem.apply_commit(range(SOURCE, 8), &[0xAB; 8])
        .expect("the source lies in the region");
    record_window(&mut mem);
    Runtime::new(mem, Budget::new(100), 100)
}

fn bytes_in(rt: &Runtime, space: AddressSpaceId, addr: u64, len: u64) -> Vec<u8> {
    rt.space_memory(space)
        .expect("a live space")
        .read(range(addr, len))
        .expect("a mapped range")
        .to_vec()
}

fn host_write_records(rt: &Runtime) -> usize {
    TraceReader::new(rt.trace().bytes())
        .map(|r| r.expect("the runtime's own stream decodes"))
        .filter(|r| matches!(r, TraceRecord::HostWrite { .. }))
        .count()
}

fn dma_wakes(rt: &Runtime) -> usize {
    TraceReader::new(rt.trace().bytes())
        .map(|r| r.expect("the runtime's own stream decodes"))
        .filter(|r| {
            matches!(
                r,
                TraceRecord::UnitWoken {
                    reason: TracedWakeReason::DmaCompletion,
                    ..
                }
            )
        })
        .count()
}

/// Runs without effects.
#[derive(Clone)]
struct Idle {
    id: UnitId,
}

impl ExecutionUnit for Idle {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        ExecutionStepResult {
            yield_reason: YieldReason::BudgetExhausted,
            consumed_cost: InstructionCost::new(budget.raw()),
            local_diagnostics: LocalDiagnostics::empty(),
            fault: None,
            syscall_args: None,
        }
    }

    fn snapshot(&self) {}
}

/// Enqueues one 8-byte put from [`SOURCE`] to [`INSIDE`] and parks on it.
#[derive(Clone)]
struct PutWaiter {
    id: UnitId,
}

impl ExecutionUnit for PutWaiter {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let request = DmaRequest::new(
            DmaDirection::Put,
            range(SOURCE, 8),
            range(INSIDE, 8),
            self.id,
        )
        .expect("a put between two mapped, disjoint ranges");
        effects.push(Effect::DmaEnqueue {
            request,
            payload: None,
        });
        ExecutionStepResult {
            yield_reason: YieldReason::DmaWait,
            consumed_cost: InstructionCost::new(budget.raw()),
            local_diagnostics: LocalDiagnostics::empty(),
            fault: None,
            syscall_args: None,
        }
    }

    fn snapshot(&self) {}
}

#[test]
fn an_lv2_effect_subset_that_no_file_settles_lands_no_write_and_stops_the_run() {
    let mut rt = recorded();
    let caller = rt.register_unit_with(|id| Idle { id });
    let write = |addr| {
        Effect::shared_write(
            range(addr, 4),
            WritePayload::new(vec![7; 4]),
            caller,
            GuestTicks::ZERO,
        )
    };
    rt.apply_lv2_effects(&[write(BESIDE), write(INSIDE)], AddressSpaceId::BOOT);
    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, BESIDE, 4), [0; 4]);
    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, INSIDE, 4), [0; 4]);
    assert_eq!(host_write_records(&rt), 0);
    assert!(rt.observations().lv2_effects.is_empty());
    assert_eq!(
        rt.lv2_host()
            .invariant_break_site_count("dispatch.lv2_effect_apply_failed"),
        0
    );
    assert_eq!(
        rt.unsettled_host_write(),
        Some(UnsettledHostWrite {
            writer: HostWriter::Lv2Effect,
            space: AddressSpaceId::BOOT,
            addr: INSIDE,
            register_file: WORD,
            owners: 1,
        })
    );
    assert_eq!(rt.step().err(), Some(StepError::HostWriteUnsettled));
}

#[test]
fn a_dma_completion_that_no_file_settles_stays_queued_wakes_nobody_and_stops_the_run() {
    let mut rt = recorded();
    let issuer = rt.register_unit_with(|id| PutWaiter { id });
    let mut stopped = None;
    for _ in 0..20 {
        match rt.step() {
            Ok(mut step) => {
                rt.commit_step(&mut step).expect("the step commits");
            }
            Err(error) => {
                stopped = Some(error);
                break;
            }
        }
    }
    assert_eq!(stopped, Some(StepError::HostWriteUnsettled));
    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, INSIDE, 8), [0; 8]);
    assert_eq!(rt.dma_queue.len(), 1, "the transfer is not retired");
    assert_eq!(
        rt.registry.effective_status(issuer),
        Some(UnitStatus::Blocked)
    );
    assert_eq!(dma_wakes(&rt), 0);
    assert_eq!(host_write_records(&rt), 0);
    assert_eq!(
        rt.unsettled_host_write(),
        Some(UnsettledHostWrite {
            writer: HostWriter::DmaCompletion,
            space: AddressSpaceId::BOOT,
            addr: INSIDE,
            register_file: WORD,
            owners: 1,
        })
    );
}

const S1: AddressSpaceId = AddressSpaceId::new(1);
const S2: AddressSpaceId = AddressSpaceId::new(2);
const SEG_SIZE: u64 = 0x40;

/// The views of one segment: space 0 outside every window, space 1 inside
/// [`WINDOW`] of its own memory, and space 2 with no register file.
const VIEW0: u64 = 0x1_0000;
const VIEW1: u64 = INSIDE;
const VIEW2: u64 = 0x3000;

#[test]
fn a_fanout_that_one_sibling_cannot_settle_lands_in_no_sibling_and_stops_the_run() {
    let mut rt = Runtime::new(GuestMemory::new(0x100), Budget::new(100), 100);
    let mut child = GuestMemory::from_regions(Vec::new()).expect("an empty region set");
    record_window(&mut child);
    rt.create_address_space_with(S1, child)
        .expect("a fresh space id");
    rt.create_address_space(S2).expect("a fresh space id");
    rt.register_shared_mapping(
        7,
        SEG_SIZE,
        &[(AddressSpaceId::BOOT, VIEW0), (S1, VIEW1), (S2, VIEW2)],
    )
    .expect("three views of one fresh key");
    rt.memory
        .apply_commit(range(VIEW0, 4), &[9; 4])
        .expect("the view region of space 0");
    let records = host_write_records(&rt);
    assert_eq!(
        rt.fanout_committed_range(AddressSpaceId::BOOT, range(VIEW0, 4), None),
        0
    );
    assert_eq!(bytes_in(&rt, S1, VIEW1, 4), [0; 4]);
    assert_eq!(bytes_in(&rt, S2, VIEW2, 4), [0; 4]);
    assert_eq!(host_write_records(&rt), records);
    assert_eq!(
        rt.unsettled_host_write(),
        Some(UnsettledHostWrite {
            writer: HostWriter::SharedViewFanout,
            space: S1,
            addr: VIEW1,
            register_file: WORD,
            owners: 1,
        })
    );
}

#[test]
fn a_placement_that_no_file_settles_returns_the_refusal_and_stops_nothing() {
    let mut rt = recorded();
    rt.register_unit_with(|id| Idle { id });
    assert_eq!(
        rt.place_bytes(AddressSpaceId::BOOT, range(INSIDE, 4), &[7; 4]),
        Err(MemError::RegisterChangeUnsettled {
            real: WORD,
            addr: INSIDE,
        })
    );
    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, INSIDE, 4), [0; 4]);
    assert_eq!(rt.unsettled_host_write(), None);
    assert!(rt.step().is_ok());
}

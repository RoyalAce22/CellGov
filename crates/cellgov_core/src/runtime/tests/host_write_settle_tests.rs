//! A host write that a register file cannot settle lands nothing and stops
//! the run by name.

use cellgov_dma::{DmaDirection, DmaRequest};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, MemError, PageSize,
    Region, RegisterExpiry, RegisterStore, RegisterWord, StagedWrite, StagingMemory,
};
use cellgov_time::{Budget, InstructionCost};
use cellgov_trace::{HostWriter, TraceReader, TraceRecord};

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

/// Forgets the register word and empties the record when the record
/// names a generation of `ended`, and says whether it did.
fn forget(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    let named = words[1].value != 0 && ended.contains(&u64::from(words[1].value));
    if named {
        words[0] = RegisterWord::UNKNOWN;
        words[1] = RegisterWord::known(0);
    }
    named
}

/// As [`forget`], and settles every change.
fn settle(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    forget(words, change);
    true
}

/// As [`forget`], and settles no change that its record names.
fn refuse(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    !forget(words, change)
}

/// A runtime whose memory maps [`WINDOW`] and holds one register file
/// with `expiry`, after a store of 1 recorded the window.
fn recorded(expiry: RegisterExpiry) -> Runtime {
    let mut mem = GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)])
        .expect("one region");
    mem.apply_commit(range(SOURCE, 8), &[0xAB; 8])
        .expect("the source lies in the region");
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .expect("no register file is declared yet");
    mem.declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside the region");
    mem.declare_registers_with_record(&[(WORD, RegisterWord::UNKNOWN)], 1, record, Some(expiry))
        .expect("an aligned word of the span");
    let mut store = StagingMemory::new();
    store.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(
        store.drain_into(&mut mem),
        Ok(1),
        "the store records the window"
    );
    Runtime::new(mem, Budget::new(100), 100)
}

fn write(rt: &mut Runtime, writer: HostWriter, addr: u64) -> Result<usize, MemError> {
    rt.host_write(writer, AddressSpaceId::BOOT, range(addr, 4), &[7; 4], None)
}

fn bytes_at(rt: &Runtime, addr: u64, len: u64) -> Vec<u8> {
    rt.memory()
        .read(range(addr, len))
        .expect("a mapped range")
        .to_vec()
}

fn generation(rt: &Runtime) -> u64 {
    let view = rt.memory().dma_view();
    view.window_generation(1, 1, WINDOW.bus_address)
        .expect("the window is mapped")
        .1
}

fn host_write_records(rt: &Runtime) -> usize {
    TraceReader::new(rt.trace().bytes())
        .map(|r| r.expect("the runtime's own stream decodes"))
        .filter(|r| matches!(r, TraceRecord::HostWrite { .. }))
        .count()
}

fn stop(writer: HostWriter, addr: u64) -> Option<UnsettledHostWrite> {
    Some(UnsettledHostWrite {
        writer,
        space: AddressSpaceId::BOOT,
        addr,
        register_file: WORD,
        owners: 1,
    })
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

/// Enqueues one 8-byte put from [`SOURCE`] to [`INSIDE`] on its first
/// step, then runs without effects.
#[derive(Clone)]
struct PutIssuer {
    id: UnitId,
    steps: u64,
}

impl ExecutionUnit for PutIssuer {
    type Snapshot = u64;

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
        self.steps += 1;
        if self.steps == 1 {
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
        }
        ExecutionStepResult {
            yield_reason: YieldReason::BudgetExhausted,
            consumed_cost: InstructionCost::new(budget.raw()),
            local_diagnostics: LocalDiagnostics::empty(),
            fault: None,
            syscall_args: None,
        }
    }

    fn snapshot(&self) -> u64 {
        self.steps
    }
}

#[test]
fn a_host_write_into_a_recorded_window_that_no_file_settles_lands_nothing_and_names_the_stop() {
    let mut rt = recorded(refuse);
    let before = (bytes_at(&rt, INSIDE, 4), generation(&rt));
    assert_eq!(
        write(&mut rt, HostWriter::DmaCompletion, INSIDE),
        Err(MemError::RegisterChangeUnsettled {
            real: WORD,
            addr: INSIDE
        })
    );
    assert_eq!((bytes_at(&rt, INSIDE, 4), generation(&rt)), before);
    assert_eq!(
        rt.memory().register_word(WORD),
        Some(RegisterWord::known(1))
    );
    assert_eq!(host_write_records(&rt), 0);
    assert!(rt.observations().host_writes.is_empty());
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::DmaCompletion, INSIDE)
    );
}

#[test]
fn every_step_after_an_unsettled_host_write_stops_with_host_write_unsettled() {
    let mut rt = recorded(refuse);
    rt.register_unit_with(|id| Idle { id });
    let _ = write(&mut rt, HostWriter::RsxMirror, INSIDE);
    assert_eq!(rt.step().err(), Some(StepError::HostWriteUnsettled));
    assert_eq!(rt.step().err(), Some(StepError::HostWriteUnsettled));
}

#[test]
fn the_first_unsettled_host_write_keeps_the_record() {
    let mut rt = recorded(refuse);
    let _ = write(&mut rt, HostWriter::DmaCompletion, INSIDE);
    let _ = write(&mut rt, HostWriter::RsxMirror, INSIDE + 4);
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::DmaCompletion, INSIDE)
    );
}

#[test]
fn a_host_write_that_the_file_settles_lands_and_stops_nothing() {
    let mut rt = recorded(settle);
    rt.register_unit_with(|id| Idle { id });
    assert_eq!(write(&mut rt, HostWriter::RsxMirror, INSIDE), Ok(0));
    assert_eq!(bytes_at(&rt, INSIDE, 4), [7; 4]);
    assert_eq!(rt.memory().register_word(WORD), Some(RegisterWord::UNKNOWN));
    assert_eq!(rt.unsettled_host_write(), None);
    assert!(rt.step().is_ok());
}

#[test]
fn a_host_write_beside_every_window_lands_over_a_file_that_settles_nothing() {
    let mut rt = recorded(refuse);
    assert_eq!(write(&mut rt, HostWriter::RsxMirror, BESIDE), Ok(0));
    assert_eq!(bytes_at(&rt, BESIDE, 4), [7; 4]);
    assert_eq!(rt.unsettled_host_write(), None);
}

#[test]
fn a_host_write_that_the_regions_refuse_keeps_that_refusal_and_stops_nothing() {
    let mut rt = recorded(refuse);
    let written = rt.host_write(
        HostWriter::RsxMirror,
        AddressSpaceId::BOOT,
        range(INSIDE, 4),
        &[7; 8],
        None,
    );
    assert!(
        matches!(written, Err(MemError::LengthMismatch)),
        "{written:?}"
    );
    assert_eq!(rt.unsettled_host_write(), None);
}

#[test]
fn a_dma_put_into_a_recorded_window_that_no_file_settles_stops_the_run_and_lands_nothing() {
    let mut rt = recorded(refuse);
    rt.register_unit_with(|id| PutIssuer { id, steps: 0 });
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
    assert_eq!(bytes_at(&rt, INSIDE, 8), [0; 8]);
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::DmaCompletion, INSIDE)
    );
}

#[test]
fn a_restore_puts_back_the_unsettled_host_write_of_its_snapshot() {
    let mut rt = recorded(refuse);
    let clear = rt.snapshot();
    let _ = write(&mut rt, HostWriter::DmaCompletion, INSIDE);
    let held = rt.snapshot();
    rt.restore_into(&clear);
    assert_eq!(rt.unsettled_host_write(), None);
    rt.restore_into(&held);
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::DmaCompletion, INSIDE)
    );
}

/// The invariant-break site the tests below give `landed_or_stopped`.
const SITE: &str = "runtime.test_host_write_refused";

#[test]
fn landed_or_stopped_answers_none_for_an_unsettled_write_and_the_count_for_a_landed_one() {
    let mut rt = recorded(settle);
    let unsettled = Err(MemError::RegisterChangeUnsettled {
        real: WORD,
        addr: INSIDE,
    });
    assert_eq!(rt.landed_or_stopped(unsettled, SITE, "unused"), None);
    assert_eq!(rt.landed_or_stopped(Ok(3), SITE, "unused"), Some(3));
    assert_eq!(rt.lv2_host().invariant_break_site_count(SITE), 0);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "the caller mapped the range")]
fn landed_or_stopped_panics_on_any_other_refusal() {
    let (mut rt, refused) = rt_unmapped_write();
    rt.landed_or_stopped(refused, SITE, "the caller mapped the range");
}

#[cfg(not(debug_assertions))]
#[test]
fn landed_or_stopped_logs_any_other_refusal_and_answers_none_in_release() {
    let (mut rt, refused) = rt_unmapped_write();
    assert_eq!(
        rt.landed_or_stopped(refused, SITE, "the caller mapped the range"),
        None
    );
    assert_eq!(rt.lv2_host().invariant_break_site_count(SITE), 1);
    assert_eq!(rt.unsettled_host_write(), None);
}

/// A runtime and the refusal of its host write past the end of every
/// region.
fn rt_unmapped_write() -> (Runtime, Result<usize, MemError>) {
    let mut rt = recorded(settle);
    let refused = write(&mut rt, HostWriter::RsxMirror, 0x8000);
    (rt, refused)
}

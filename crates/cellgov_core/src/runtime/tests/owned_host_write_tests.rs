//! A host write of a byte that a device owns, or a DMA transfer that reads
//! or writes one, lands nothing and stops the run by name.

use cellgov_dma::{DmaDirection, DmaRequest};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, MemError, OwnedBytes, PageSize, Region,
    RegisterStore, RegisterWord,
};
use cellgov_time::{Budget, InstructionCost};
use cellgov_trace::HostWriter;

use super::*;
use crate::runtime::StepError;

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;
/// The 8 bytes that the device owns.
const OWNED: u64 = 0x1080;
const OWNED_LEN: u64 = 8;
/// A main-storage range beside the owned bytes.
const BESIDE: u64 = OWNED + OWNED_LEN;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).expect("in-range test address")
}

fn refuse(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

/// The 8 bytes at the value of the file's one word.
fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), OWNED_LEN)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

/// A runtime whose device owns [`OWNED`].
fn owning() -> Runtime {
    let mut mem = GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)])
        .expect("one region");
    mem.declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside the region");
    mem.declare_registers(&[(WORD, RegisterWord::known(OWNED as u32))], refuse)
        .expect("an aligned word of the span");
    mem.declare_register_owner(WORD, at_word)
        .expect("the word is declared");
    Runtime::new(mem, Budget::new(100), 100)
}

fn write(rt: &mut Runtime, addr: u64) -> Result<usize, MemError> {
    rt.host_write(
        HostWriter::RsxMirror,
        AddressSpaceId::BOOT,
        range(addr, 4),
        &[7; 4],
        None,
    )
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

/// Enqueues one 8-byte transfer on its first step, then runs without
/// effects.
#[derive(Clone)]
struct Issuer {
    id: UnitId,
    direction: DmaDirection,
    source: u64,
    destination: u64,
    steps: u64,
}

impl ExecutionUnit for Issuer {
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
                self.direction,
                range(self.source, 8),
                range(self.destination, 8),
                self.id,
            )
            .expect("a transfer between two disjoint ranges");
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

/// Steps `rt` until a step fails, at most 20 times, and gives the error.
fn run_to_stop(rt: &mut Runtime) -> Option<StepError> {
    for _ in 0..20 {
        match rt.step() {
            Ok(mut step) => {
                rt.commit_step(&mut step).expect("the step commits");
            }
            Err(error) => return Some(error),
        }
    }
    None
}

#[test]
fn a_host_write_of_an_owned_byte_lands_nothing_and_names_the_stop() {
    let mut rt = owning();
    assert_eq!(
        write(&mut rt, OWNED + 6),
        Err(MemError::OwnedByDevice {
            addr: OWNED + 6,
            real: WORD,
            owners: 1
        })
    );
    assert!(rt.observations().host_writes.is_empty());
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::RsxMirror, OWNED + 6)
    );
    assert_eq!(rt.memory().owned_in(OWNED, 1), Some((OWNED, WORD)));
    assert_eq!(
        rt.memory().read(range(BESIDE, 2)).expect("mapped").to_vec(),
        [0; 2]
    );
}

#[test]
fn a_host_write_that_starts_before_the_owned_bytes_names_the_first_owned_byte() {
    let mut rt = owning();
    assert_eq!(
        write(&mut rt, OWNED - 2),
        Err(MemError::OwnedByDevice {
            addr: OWNED,
            real: WORD,
            owners: 1
        })
    );
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::RsxMirror, OWNED - 2)
    );
}

#[test]
fn a_host_write_that_ends_at_the_first_owned_byte_lands() {
    let mut rt = owning();
    assert_eq!(write(&mut rt, OWNED - 4), Ok(0));
    assert_eq!(rt.unsettled_host_write(), None);
}

#[test]
fn a_host_write_beside_the_owned_bytes_lands() {
    let mut rt = owning();
    assert_eq!(write(&mut rt, BESIDE), Ok(0));
    assert_eq!(
        rt.memory().read(range(BESIDE, 4)).expect("mapped").to_vec(),
        [7; 4]
    );
    assert_eq!(rt.unsettled_host_write(), None);
}

#[test]
fn landed_or_stopped_answers_none_for_an_owned_byte_and_logs_nothing() {
    let site = "runtime.test_owned_host_write";
    let mut rt = owning();
    let refused = write(&mut rt, OWNED);
    assert_eq!(rt.landed_or_stopped(refused, site, "unused"), None);
    assert_eq!(rt.lv2_host().invariant_break_site_count(site), 0);
}

#[test]
fn a_dma_get_from_owned_bytes_stops_the_run_by_name() {
    let mut rt = owning();
    rt.register_unit_with(|id| Issuer {
        id,
        direction: DmaDirection::Get,
        source: OWNED,
        destination: 0x100,
        steps: 0,
    });
    assert_eq!(run_to_stop(&mut rt), Some(StepError::HostWriteUnsettled));
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::DmaCompletion, OWNED)
    );
    assert_eq!(rt.dma_queue.len(), 1);
}

#[test]
fn a_dma_put_into_owned_bytes_stops_the_run_and_lands_nothing() {
    let mut rt = owning();
    rt.register_unit_with(|id| Issuer {
        id,
        direction: DmaDirection::Put,
        source: 0x100,
        destination: OWNED,
        steps: 0,
    });
    write(&mut rt, 0x100).expect("the source lies beside the owned bytes");
    assert_eq!(run_to_stop(&mut rt), Some(StepError::HostWriteUnsettled));
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::DmaCompletion, OWNED)
    );
    assert_eq!(rt.dma_queue.len(), 1);
    let main = rt.memory().regions().next().expect("one region").bytes();
    assert_eq!(main[OWNED as usize..(OWNED + OWNED_LEN) as usize], [0; 8]);
}

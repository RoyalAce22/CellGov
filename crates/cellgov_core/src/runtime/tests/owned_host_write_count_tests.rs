//! A host write or a DMA transfer at a byte that two register files own
//! stops the run naming the lowest file and counting both owners.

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
/// The lower file, which owns `[0x1080, 0x1088)`.
const WORD_A: u64 = SPAN.0 + 0x10;
/// The higher file, which owns `[0x1084, 0x108C)`.
const WORD_B: u64 = SPAN.0 + 0x100;
const OWNED_LEN: u64 = 8;
/// The first byte that both files own.
const SHARED: u64 = 0x1084;
/// A byte that only file A owns.
const ONLY_A: u64 = 0x1080;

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

/// A runtime in which file A owns the 8 bytes at [`ONLY_A`] and file B
/// owns the 8 bytes at [`SHARED`].
fn owning_twice() -> Runtime {
    let mut mem = GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)])
        .expect("one region");
    mem.declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside the region");
    for (word, at) in [(WORD_A, ONLY_A), (WORD_B, SHARED)] {
        mem.declare_registers(&[(word, RegisterWord::known(at as u32))], refuse)
            .expect("an aligned word of the span");
        mem.declare_register_owner(word, at_word)
            .expect("the word is declared");
    }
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

fn stop(writer: HostWriter, addr: u64, owners: u32) -> Option<UnsettledHostWrite> {
    Some(UnsettledHostWrite {
        writer,
        space: AddressSpaceId::BOOT,
        addr,
        register_file: WORD_A,
        owners,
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

fn run_transfer(direction: DmaDirection, source: u64, destination: u64) -> Runtime {
    let mut rt = owning_twice();
    rt.register_unit_with(|id| Issuer {
        id,
        direction,
        source,
        destination,
        steps: 0,
    });
    assert_eq!(run_to_stop(&mut rt), Some(StepError::HostWriteUnsettled));
    rt
}

#[test]
fn a_host_write_of_a_shared_byte_counts_both_owners() {
    let mut rt = owning_twice();
    assert_eq!(
        write(&mut rt, SHARED),
        Err(MemError::OwnedByDevice {
            addr: SHARED,
            real: WORD_A,
            owners: 2
        })
    );
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::RsxMirror, SHARED, 2)
    );
}

#[test]
fn a_host_write_whose_first_owned_byte_has_one_owner_counts_one() {
    let mut rt = owning_twice();
    assert_eq!(
        write(&mut rt, ONLY_A),
        Err(MemError::OwnedByDevice {
            addr: ONLY_A,
            real: WORD_A,
            owners: 1
        })
    );
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::RsxMirror, ONLY_A, 1)
    );
}

#[test]
fn a_host_write_over_both_owned_ranges_counts_only_the_owners_of_its_first_owned_byte() {
    let mut rt = owning_twice();
    let written = rt.host_write(
        HostWriter::RsxMirror,
        AddressSpaceId::BOOT,
        range(ONLY_A, OWNED_LEN),
        &[7; 8],
        None,
    );
    assert_eq!(
        written,
        Err(MemError::OwnedByDevice {
            addr: ONLY_A,
            real: WORD_A,
            owners: 1
        })
    );
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::RsxMirror, ONLY_A, 1)
    );
}

#[test]
fn a_dma_get_from_a_shared_byte_counts_both_owners() {
    let rt = run_transfer(DmaDirection::Get, SHARED, 0x100);
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::DmaCompletion, SHARED, 2)
    );
}

#[test]
fn a_dma_put_into_a_shared_byte_counts_both_owners() {
    let rt = run_transfer(DmaDirection::Put, 0x100, SHARED);
    assert_eq!(
        rt.unsettled_host_write(),
        stop(HostWriter::DmaCompletion, SHARED, 2)
    );
}

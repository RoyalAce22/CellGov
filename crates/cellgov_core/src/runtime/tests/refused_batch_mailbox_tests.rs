//! A commit whose batch the pipeline refuses does not serve the SPU
//! thread's interrupt mailbox.

use cellgov_effects::{Effect, WritePayload};
use cellgov_exec::{ExecutionStepResult, LocalDiagnostics, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv2::spu::user_event;
use cellgov_time::{GuestTicks, InstructionCost};

use super::tests::started;
use crate::commit::CommitError;
use crate::runtime::Runtime;

const PORT: u32 = 3;

/// The end of the setup's memory; a write here is outside it.
const MEMORY_END: u64 = 0x1000;

/// A write address inside the setup's memory that no setup word uses.
const INSIDE: u64 = 0x800;

/// The SPU's commit of one 4-byte write at `to`, after a step that
/// raised its interrupt mailbox.
fn commit_spu_write(
    rt: &mut Runtime,
    spu: cellgov_event::UnitId,
    to: u64,
) -> Result<(), CommitError> {
    rt.last_scheduled_unit = Some(spu);
    let result = ExecutionStepResult {
        yield_reason: YieldReason::BudgetExhausted,
        consumed_cost: InstructionCost::ONE,
        local_diagnostics: LocalDiagnostics::empty(),
        fault: None,
        syscall_args: None,
    };
    let write = Effect::shared_write(
        ByteRange::new(GuestAddr::new(to), 4).expect("a test range"),
        WritePayload::new(vec![7; 4]),
        spu,
        GuestTicks::ZERO,
    );
    rt.commit_unchecked(&result, &[write]).map(|_| ())
}

fn queued(rt: &Runtime, queue: u32) -> usize {
    rt.lv2_host()
        .event_queues()
        .lookup(queue)
        .expect("the queue")
        .len()
}

#[test]
fn a_refused_batch_sends_no_event_for_a_throw() {
    let (mut rt, spu, _, queue) = started(user_event::THROW | PORT << user_event::PORT_SHIFT);

    let refused = commit_spu_write(&mut rt, spu, MEMORY_END);

    assert_eq!(refused, Err(CommitError::OutOfRange { effect_index: 0 }));
    assert_eq!(queued(&rt, queue), 0);
}

#[test]
fn a_committed_batch_sends_the_event_for_a_throw() {
    let (mut rt, spu, _, queue) = started(user_event::THROW | PORT << user_event::PORT_SHIFT);

    commit_spu_write(&mut rt, spu, INSIDE).expect("the batch commits");

    assert_eq!(queued(&rt, queue), 1);
}

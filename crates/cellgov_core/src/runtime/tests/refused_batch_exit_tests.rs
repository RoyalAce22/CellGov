//! A commit whose batch the pipeline refuses settles no SPU thread exit:
//! the thread's queued transfers stay queued and the join does not
//! return.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionStepResult, LocalDiagnostics, UnitStatus, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_time::{GuestTicks, InstructionCost};

use super::exit_dma_tests::exiting_group;
use crate::commit::CommitError;
use crate::runtime::Runtime;

/// The end of the setup's memory; a write here is outside it.
const MEMORY_END: u64 = 0x1000;

/// A write address inside the setup's memory that no put targets.
const INSIDE: u64 = 0x800;

/// Thread exit with the status in the outbound mailbox.
const THREAD_EXIT: u32 = 0x102;

/// The exiting SPU's last commit: a Finished yield with one 4-byte
/// write at `to`.
fn commit_exit(rt: &mut Runtime, spu: UnitId, to: u64) -> Result<(), CommitError> {
    rt.last_scheduled_unit = Some(spu);
    let result = ExecutionStepResult {
        yield_reason: YieldReason::Finished,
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

#[test]
fn a_refused_exit_batch_lands_no_queued_put_and_wakes_no_joiner() {
    let (mut rt, spu, joiner) = exiting_group(THREAD_EXIT);

    let refused = commit_exit(&mut rt, spu, MEMORY_END);

    assert_eq!(refused, Err(CommitError::OutOfRange { effect_index: 0 }));
    assert_eq!(rt.memory().as_bytes()[0x200], 0);
    assert_eq!(rt.dma_queue.len(), 2);
    assert_eq!(
        rt.registry.effective_status(joiner),
        Some(UnitStatus::Blocked)
    );
}

#[test]
fn a_committed_exit_batch_lands_the_thread_put_and_wakes_the_joiner() {
    let (mut rt, spu, joiner) = exiting_group(THREAD_EXIT);

    commit_exit(&mut rt, spu, INSIDE).expect("the batch commits");

    assert_eq!(rt.memory().as_bytes()[0x200], 0xAB);
    assert_eq!(rt.dma_queue.len(), 1);
    assert_eq!(
        rt.registry.effective_status(joiner),
        Some(UnitStatus::Runnable)
    );
}

//! A step whose batch the commit pipeline refuses advances no RSX work:
//! the RSX does not consume the FIFO or complete a pending flip after
//! the refused batch.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_time::{Budget, GuestTicks, InstructionCost};

use crate::commit::CommitError;
use crate::runtime::Runtime;

/// The end of the one region; a write here is outside every region.
const REGION_END: u64 = 0x1000;

/// A write address inside the region and below the FIFO's commands.
const INSIDE: u64 = 0x800;

/// The FIFO put offset. The zeroed region holds no-op commands up to it.
const PUT: u32 = 0x40;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).expect("in-range test address")
}

/// A runtime with one region that an identity I/O map covers.
fn runtime() -> Runtime {
    let mem = GuestMemory::from_regions(vec![Region::new(
        0,
        REGION_END as usize,
        "main",
        PageSize::Page4K,
    )])
    .expect("one region");
    let mut rt = Runtime::new(mem, Budget::new(1), 100);
    rt.lv2_host_mut().seed_rsx_iomap(0, 0, REGION_END as u32);
    rt
}

/// Writes 4 bytes at `to` and yields at its budget.
#[derive(Clone)]
struct Writer {
    id: UnitId,
    to: u64,
}

impl ExecutionUnit for Writer {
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
        effects.push(Effect::shared_write(
            range(self.to, 4),
            WritePayload::new(vec![7; 4]),
            self.id,
            GuestTicks::ZERO,
        ));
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

/// Steps the one unit that writes at `to`, and commits its step.
fn commit_write(rt: &mut Runtime, to: u64) -> Result<(), CommitError> {
    rt.register_unit_with(|id| Writer { id, to });
    let mut step = rt.step().expect("the unit's step");
    rt.commit_step(&mut step).map(|_| ())
}

#[test]
fn a_step_whose_batch_the_pipeline_refuses_leaves_the_fifo_get_alone() {
    let mut rt = runtime();
    rt.rsx_cursor_mut().set_put(PUT);

    let refused = commit_write(&mut rt, REGION_END);

    assert_eq!(refused, Err(CommitError::OutOfRange { effect_index: 0 }));
    assert_eq!(rt.rsx_cursor().get(), 0);
}

#[test]
fn a_step_whose_batch_commits_consumes_the_fifo_to_put() {
    let mut rt = runtime();
    rt.rsx_cursor_mut().set_put(PUT);

    commit_write(&mut rt, INSIDE).expect("the batch commits");

    assert_eq!(rt.rsx_cursor().get(), PUT);
}

#[test]
fn a_step_whose_batch_the_pipeline_refuses_completes_no_pending_flip() {
    let mut rt = runtime();
    rt.rsx_flip_mut().request_flip(0);

    let refused = commit_write(&mut rt, REGION_END);

    assert_eq!(refused, Err(CommitError::OutOfRange { effect_index: 0 }));
    assert!(rt.rsx_flip().pending());
}

#[test]
fn a_step_whose_batch_commits_completes_the_pending_flip() {
    let mut rt = runtime();
    rt.rsx_flip_mut().request_flip(0);

    commit_write(&mut rt, INSIDE).expect("the batch commits");

    assert!(!rt.rsx_flip().pending());
}

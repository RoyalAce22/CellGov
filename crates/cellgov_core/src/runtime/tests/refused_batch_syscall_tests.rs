//! A step whose batch the commit pipeline refuses dispatches no system
//! call: the refused batch is the run's last guest-visible event.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_time::{Budget, GuestTicks, InstructionCost};
use cellgov_trace::{TraceReader, TraceRecord};

use crate::commit::CommitError;
use crate::runtime::types::RuntimeMode;
use crate::runtime::Runtime;

/// The two out-parameters of `sys_time_get_current_time`.
const SEC_OUT: u64 = 0x2000;
const NSEC_OUT: u64 = 0x2008;

/// A byte no out-parameter write leaves in both words.
const SEED: u8 = 0xFF;

/// The end of the one region; a write here is outside every region.
const REGION_END: u64 = 0x4000;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).expect("in-range test address")
}

/// A traced runtime with one region whose out-parameters hold [`SEED`].
fn runtime() -> Runtime {
    let mut mem = GuestMemory::from_regions(vec![Region::new(
        0,
        REGION_END as usize,
        "main",
        PageSize::Page4K,
    )])
    .expect("one region");
    mem.apply_commit(range(SEC_OUT, 16), &[SEED; 16])
        .expect("the out-parameters lie in the region");
    let mut rt = Runtime::new(mem, Budget::new(100), 100);
    rt.set_mode(RuntimeMode::FullTrace);
    rt
}

fn syscall_entries(rt: &Runtime) -> usize {
    TraceReader::new(rt.trace().bytes())
        .map(|r| r.expect("the runtime's own stream decodes"))
        .filter(|r| matches!(r, TraceRecord::SyscallEntered { .. }))
        .count()
}

/// Writes 4 bytes at `to` and calls `sys_time_get_current_time` with
/// [`SEC_OUT`] and [`NSEC_OUT`] in the same step.
#[derive(Clone)]
struct WriteThenCall {
    id: UnitId,
    to: u64,
}

impl ExecutionUnit for WriteThenCall {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        effects.push(Effect::shared_write(
            range(self.to, 4),
            WritePayload::new(vec![7; 4]),
            self.id,
            GuestTicks::ZERO,
        ));
        let mut args = [0u64; 9];
        args[0] = cellgov_ps3_abi::lv2::syscall::TIME_GET_CURRENT_TIME;
        args[1] = SEC_OUT;
        args[2] = NSEC_OUT;
        ExecutionStepResult {
            yield_reason: YieldReason::Syscall,
            consumed_cost: InstructionCost::new(1),
            local_diagnostics: LocalDiagnostics::with_pc(0x1000),
            fault: None,
            syscall_args: Some(args),
        }
    }

    fn snapshot(&self) {}
}

/// Steps the one unit that writes at `to` and calls, and commits its step.
fn commit_write_then_call(rt: &mut Runtime, to: u64) -> Result<(), CommitError> {
    rt.register_unit_with(|id| WriteThenCall { id, to });
    let mut step = rt.step().expect("the unit's step");
    rt.commit_step(&mut step).map(|_| ())
}

#[test]
fn a_step_whose_batch_the_pipeline_refuses_dispatches_no_system_call() {
    let mut rt = runtime();

    let refused = commit_write_then_call(&mut rt, REGION_END);

    assert_eq!(refused, Err(CommitError::OutOfRange { effect_index: 0 }));
    assert_eq!(syscall_entries(&rt), 0);
    assert_eq!(
        rt.memory()
            .read(range(SEC_OUT, 16))
            .expect("mapped")
            .to_vec(),
        [SEED; 16]
    );
    assert!(rt.observations().lv2_effects.is_empty());
}

#[test]
fn a_step_whose_batch_commits_dispatches_its_system_call() {
    let mut rt = runtime();

    commit_write_then_call(&mut rt, 0x3000).expect("the batch commits");

    assert_eq!(syscall_entries(&rt), 1);
}

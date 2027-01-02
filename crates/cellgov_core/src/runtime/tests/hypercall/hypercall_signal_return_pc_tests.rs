//! A thread that holds a syscall return takes its slot in the running
//! threads only with the SRR0 of its `sc`, where lv1's return goes.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    BoundaryRegisters, ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus,
    YieldReason,
};
use cellgov_lv1::{PausedThreadState, RunningThreads};
use cellgov_time::{Budget, GuestTicks, InstructionCost};

use super::{registers, running_threads, DEC_AT_ZERO, EE_CLEAR_MSR, TARGET_PC};
use crate::registry::UnitRegistry;

/// A PPE thread 1 that gives boundary registers and no SRR0 for its
/// `sc`.
#[derive(Clone)]
struct NoSrr0 {
    id: UnitId,
}

impl ExecutionUnit for NoSrr0 {
    type Snapshot = ();
    fn unit_id(&self) -> UnitId {
        self.id
    }
    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }
    fn ppe_thread(&self) -> Option<u8> {
        Some(1)
    }
    fn boundary_registers(&self, _tick: GuestTicks, _time_base: u64) -> Option<BoundaryRegisters> {
        Some(BoundaryRegisters {
            pc: TARGET_PC,
            msr: EE_CLEAR_MSR,
            dec: DEC_AT_ZERO,
        })
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        ExecutionStepResult::yielded(YieldReason::Finished, InstructionCost::new(1))
    }
    fn snapshot(&self) {}
}

#[test]
fn a_thread_that_holds_a_syscall_return_and_gives_no_srr0_gives_no_registers() {
    let mut registry = UnitRegistry::new();
    let id = registry.register_with(|id| NoSrr0 { id });
    assert_eq!(
        running_threads(
            &registry,
            &PausedThreadState::default(),
            GuestTicks::ZERO,
            0
        ),
        RunningThreads([None, registers()])
    );
    registry.set_syscall_return(id, 0);
    assert_eq!(
        running_threads(
            &registry,
            &PausedThreadState::default(),
            GuestTicks::ZERO,
            0
        ),
        RunningThreads([None, None])
    );
}

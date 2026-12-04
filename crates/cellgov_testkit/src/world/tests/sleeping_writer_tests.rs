//! The sleeping writer -- a timed-sleep syscall step, then a write step, each retiring the whole budget.

use super::*;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_mem::GuestMemory;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_time::{Budget, InstructionCost};

#[test]
fn the_sleep_step_names_the_sleep_syscall_and_the_write_step_finishes() {
    let mem = GuestMemory::new(16);
    let ctx = ExecutionContext::new(&mem);
    let range = ByteRange::new(GuestAddr::new(8), 4).unwrap();
    let mut unit = SleepingWriter::new(UnitId::new(0), 250, range, 0x5A);
    let budget = Budget::new(9);
    let mut effects = Vec::new();

    let sleep = unit.run_until_yield(budget, &ctx, &mut effects);
    assert_eq!(sleep.yield_reason, YieldReason::Syscall);
    assert_eq!(sleep.consumed_cost, InstructionCost::new(9));
    assert_eq!(sleep.local_diagnostics.pc, Some(0x1000));
    let args = sleep
        .syscall_args
        .expect("the sleep step carries arguments");
    assert_eq!(args[0], cellgov_ps3_abi::lv2::syscall::TIMER_USLEEP);
    assert_eq!(args[1], 250);
    assert!(effects.is_empty(), "the sleep step writes nothing");
    assert_eq!(unit.status(), UnitStatus::Runnable);

    let write = unit.run_until_yield(budget, &ctx, &mut effects);
    assert_eq!(write.yield_reason, YieldReason::Finished);
    assert_eq!(write.consumed_cost, InstructionCost::new(9));
    assert_eq!(write.syscall_args, None);
    assert_eq!(effects.len(), 1, "the write step emits the one write");
    assert!(matches!(effects[0], Effect::SharedWriteIntent { .. }));
    assert_eq!(unit.status(), UnitStatus::Finished);
}

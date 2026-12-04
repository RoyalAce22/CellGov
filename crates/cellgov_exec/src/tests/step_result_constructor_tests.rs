//! ExecutionStepResult constructors.

use super::*;

#[test]
fn yielded_sets_reason_and_cost_and_nothing_else() {
    let r = ExecutionStepResult::yielded(YieldReason::Finished, InstructionCost::new(5));
    assert_eq!(r.yield_reason, YieldReason::Finished);
    assert_eq!(r.consumed_cost, InstructionCost::new(5));
    assert_eq!(r.local_diagnostics, LocalDiagnostics::empty());
    assert_eq!(r.fault, None);
    assert_eq!(r.syscall_args, None);
    assert!(r.is_well_formed());
}

#[test]
fn spent_charges_the_whole_budget() {
    let r = ExecutionStepResult::spent(YieldReason::BudgetExhausted, Budget::new(37));
    assert_eq!(
        r,
        ExecutionStepResult::yielded(YieldReason::BudgetExhausted, InstructionCost::new(37))
    );
}

#[test]
fn syscall_carries_its_arguments() {
    let mut args = [0u64; 9];
    args[0] = 144;
    args[8] = 0xDEAD;
    let r = ExecutionStepResult::syscall(InstructionCost::new(3), args);
    assert_eq!(r.yield_reason, YieldReason::Syscall);
    assert_eq!(r.consumed_cost, InstructionCost::new(3));
    assert_eq!(r.local_diagnostics, LocalDiagnostics::empty());
    assert_eq!(r.fault, None);
    assert_eq!(r.syscall_args, Some(args));
    assert!(r.is_well_formed());
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "Fault needs a payload")]
fn yielded_refuses_a_fault_in_a_debug_build() {
    let _ = ExecutionStepResult::yielded(YieldReason::Fault, InstructionCost::ZERO);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "Syscall needs a payload")]
fn spent_refuses_a_syscall_in_a_debug_build() {
    let _ = ExecutionStepResult::spent(YieldReason::Syscall, Budget::new(1));
}

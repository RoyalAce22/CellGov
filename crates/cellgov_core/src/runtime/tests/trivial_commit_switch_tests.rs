//! The host switch over the trivial-step commit fast path.

use cellgov_event::UnitId;
use cellgov_exec::{ExecutionStepResult, YieldReason};
use cellgov_mem::GuestMemory;
use cellgov_time::{Budget, InstructionCost};

use crate::runtime::state::Runtime;
use crate::runtime::types::RuntimeMode;

/// A step that retired its budget and left nothing to commit.
fn trivial_step() -> ExecutionStepResult {
    ExecutionStepResult::yielded(YieldReason::BudgetExhausted, InstructionCost::new(1))
}

fn fault_driven() -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(64), Budget::new(1), 1);
    rt.set_mode(RuntimeMode::FaultDriven);
    rt
}

#[test]
fn a_trivial_step_takes_the_fast_path_by_default() {
    let rt = fault_driven();
    assert!(rt.trivial_commit_eligible(UnitId::new(0), &trivial_step(), &[]));
}

#[test]
fn only_the_unit_behind_an_spu_area_leaves_the_fast_path() {
    use crate::runtime::spu_privilege_1::tests::{runtime, SPU};
    let mut rt = runtime();
    rt.set_mode(RuntimeMode::FaultDriven);
    let spu = rt.spu_areas.0[&SPU].unit;
    for unit in 0..4 {
        let unit = UnitId::new(spu.raw() + unit);
        let eligible = rt.trivial_commit_eligible(unit, &trivial_step(), &[]);
        assert_eq!(eligible, unit != spu, "{unit:?}");
    }
}

#[test]
fn a_forbidden_fast_path_sends_a_trivial_step_through_the_full_commit() {
    let mut rt = fault_driven();
    rt.set_trivial_commit_fast_path(false);
    assert!(!rt.trivial_commit_eligible(UnitId::new(0), &trivial_step(), &[]));
}

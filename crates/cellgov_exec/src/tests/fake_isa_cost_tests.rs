//! FakeIsaUnit step cost -- every step retires the whole budget it was given.

use super::*;
use cellgov_mem::GuestMemory;

#[test]
fn every_step_retires_the_whole_budget() {
    let mem = GuestMemory::new(16);
    let budget = Budget::new(7);
    let mut unit = FakeIsaUnit::new(UnitId::new(0), vec![FakeOp::LoadImm(1), FakeOp::End]);
    let mut costs = Vec::new();
    for _ in 0..3 {
        let mut effects = Vec::new();
        let r = unit.run_until_yield(budget, &ExecutionContext::new(&mem), &mut effects);
        costs.push(r.consumed_cost);
    }
    assert_eq!(
        costs,
        vec![InstructionCost::new(7); 3],
        "a load, an end and a step past the end each spend the budget"
    );
}

//! A fault discards the read that caused it, so the relation never sees the conflict in that execution.
//! A workload whose read commits on the baseline can demand the faulting reversal.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::Runtime;
use cellgov_effects::FaultKind;
use cellgov_exec::fake_isa::{FakeIsaUnit, FakeOp, FAKE_FAULT_CODE};
use cellgov_explore::classify::OutcomeClass;
use cellgov_explore::observer::observe_decisions;
use cellgov_explore::util::{run_to_stall, StopReason};
use cellgov_explore::{explore_optimal, ExplorationConfig};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_time::Budget;

/// Memory starts at zero, so the fault persists until the writer sets this byte.
const GATE: u64 = 0;

const FAULTER: cellgov_event::UnitId = cellgov_event::UnitId::new(1);

fn a_write_decides_a_fault() -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(64), Budget::new(1), 200);
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(
            id,
            vec![
                FakeOp::LoadImm(1),
                FakeOp::SharedStore { addr: GATE, len: 1 },
                FakeOp::End,
            ],
        )
    });
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(id, vec![FakeOp::FaultIfZero { addr: GATE }, FakeOp::End])
    });
    rt
}

/// Both units reach tick 1 together. The writer has the lower id and stores before the read.
fn the_faulter_reads_a_tick_later() -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(64), Budget::new(1), 200);
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(
            id,
            vec![
                FakeOp::LoadImm(1),
                FakeOp::SharedStore { addr: GATE, len: 1 },
                FakeOp::End,
            ],
        )
    });
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(
            id,
            vec![
                FakeOp::LoadImm(0),
                FakeOp::FaultIfZero { addr: GATE },
                FakeOp::End,
            ],
        )
    });
    rt
}

/// The faulting unit has the lower id, so the baseline reads zero and discards the read.
fn the_faulter_holds_the_lower_id() -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(64), Budget::new(1), 200);
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(id, vec![FakeOp::FaultIfZero { addr: GATE }, FakeOp::End])
    });
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(
            id,
            vec![
                FakeOp::LoadImm(1),
                FakeOp::SharedStore { addr: GATE, len: 1 },
                FakeOp::End,
            ],
        )
    });
    rt
}

fn the_same_workload_past_the_gate() -> Runtime {
    let mut rt = a_write_decides_a_fault();
    rt.place_bytes(
        cellgov_core::AddressSpaceId::BOOT,
        ByteRange::new(GuestAddr::new(GATE), 1).unwrap(),
        &[1],
    )
    .unwrap();
    rt
}

#[test]
fn the_workload_faults_under_one_order_and_not_the_other() {
    let mut faults = a_write_decides_a_fault();
    assert_eq!(
        run_to_stall(&mut faults, 200),
        StopReason::Faulted(FaultKind::Guest(FAKE_FAULT_CODE)),
        "the faulter's read at tick 0 runs before the writer's store at tick 1",
    );

    let mut runs = the_same_workload_past_the_gate();
    assert_eq!(
        run_to_stall(&mut runs, 200),
        StopReason::Stalled,
        "the same two programs finish once the gate byte is set, so the fault \
         is the schedule's and not the workload's",
    );
}

#[test]
fn a_faulted_step_records_no_event() {
    let mut rt = a_write_decides_a_fault();
    let (log, stop) = observe_decisions(&mut rt);
    assert_eq!(stop, StopReason::Faulted(FaultKind::Guest(FAKE_FAULT_CODE)));
    assert!(
        log.points().iter().all(|point| point.chosen != FAULTER),
        "the run stops at the fault, so the faulter contributes no event",
    );
    assert_eq!(
        log.len(),
        1,
        "the lowest-clock order commits the writer's first step, then the faulter's step \
         faults and claims no point of its own",
    );
}

#[test]
fn a_schedule_decided_fault_withdraws_the_verdict() {
    let result = explore_optimal(
        the_faulter_reads_a_tick_later,
        &ExplorationConfig::default(),
    );
    assert_eq!(
        result.baseline_stop,
        StopReason::Stalled,
        "the search's own first order runs the writer's store first, so the \
         baseline never sees the gate at zero",
    );

    let reversal = result
        .schedules
        .iter()
        .find(|record| record.alternate_choice == FAULTER)
        .expect("the search owes the order that puts the faulter first");
    assert_eq!(
        reversal.stop,
        StopReason::Faulted(FaultKind::Guest(FAKE_FAULT_CODE)),
        "the reversed order reads the gate at zero and faults",
    );
    assert!(reversal.truncated);
    assert_eq!(result.schedules_truncated, 1);
    assert_eq!(
        result.schedules_refused, 0,
        "the guest's own step failed; the model refused nothing",
    );

    assert_eq!(
        result.classes_explored, None,
        "a truncated alternate is a class the search did not cover",
    );
    assert_eq!(
        result.outcome,
        OutcomeClass::Inconclusive,
        "one order faults, so the search refuses to call the workload stable",
    );
}

#[test]
fn a_baseline_that_faults_first_leaves_the_relation_nothing_to_read() {
    let result = explore_optimal(
        the_faulter_holds_the_lower_id,
        &ExplorationConfig::default(),
    );
    assert_eq!(
        result.baseline_stop,
        StopReason::Faulted(FaultKind::Guest(FAKE_FAULT_CODE)),
        "the lowest runnable id goes first, so the faulter reads the gate at zero",
    );
    assert_eq!(
        result.baseline_steps, 0,
        "the faulted step is no event, so the baseline committed nothing",
    );
    assert!(
        result.schedules.is_empty(),
        "a truncated baseline reads no races, so it owes no alternate",
    );
    assert_eq!(
        result.outcome,
        OutcomeClass::Inconclusive,
        "the search reached one order, it faulted, and that withdraws the verdict",
    );
    assert_eq!(result.classes_explored, None);
}

#[test]
fn the_same_workload_past_the_gate_reaches_a_verdict() {
    let result = explore_optimal(
        the_same_workload_past_the_gate,
        &ExplorationConfig::default(),
    );
    assert_eq!(result.baseline_stop, StopReason::Stalled);
    assert!(!result.baseline_stop.is_truncated());
    assert_ne!(
        result.outcome,
        OutcomeClass::Inconclusive,
        "the gate byte is the only difference, so this run has to answer",
    );
    assert!(result.classes_explored.is_some());
}

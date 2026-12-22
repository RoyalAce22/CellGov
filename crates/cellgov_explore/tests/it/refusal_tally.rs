//! Refusals are a subset of alternate truncations. Neither count includes the baseline run,
//! but a truncated baseline marks each recorded alternate truncated.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::Runtime;
use cellgov_exec::fake_isa::{FakeIsaUnit, FakeOp};
use cellgov_explore::backtrack::explore_backtrack;
use cellgov_explore::classify::ExplorationResult;
use cellgov_explore::config::ExplorationConfig;
use cellgov_explore::explorer::explore_window;
use cellgov_explore::StopClass;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_testkit::world::{CountingUnit, WritingUnit};
use cellgov_time::Budget;

/// Memory starts at zero, so the read changes only if the writer runs first.
const GATE: u64 = 32;

fn baseline_faults_alone() -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(64), Budget::new(4), 200);
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(id, vec![FakeOp::FaultIfZero { addr: GATE }, FakeOp::End])
    });
    rt
}

/// The writer's lower id puts its store before the read in the baseline.
fn an_alternate_faults() -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(64), Budget::new(4), 200);
    let gate = ByteRange::new(GuestAddr::new(GATE), 1).unwrap();
    rt.register_unit_with(|id| WritingUnit::of_value(id, 1, gate, 0xaa));
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(id, vec![FakeOp::FaultIfZero { addr: GATE }, FakeOp::End])
    });
    rt
}

/// A stride of one full memory size makes any nonzero index invalid.
const MEMORY: usize = 64;

/// The reader's lower id makes the baseline index zero. The reversal reads `0xaa` and stores out of range.
fn an_alternate_is_refused() -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(MEMORY), Budget::new(4), 200);
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(
            id,
            vec![
                FakeOp::SharedLoad { addr: GATE, len: 1 },
                FakeOp::SharedStoreIndexed {
                    base: 0,
                    stride: MEMORY as u64,
                    len: 4,
                },
                FakeOp::End,
            ],
        )
    });
    let gate = ByteRange::new(GuestAddr::new(GATE), 1).unwrap();
    rt.register_unit_with(|id| WritingUnit::of_value(id, 1, gate, 0xaa));
    rt
}

fn nothing_refuses() -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(64), Budget::new(4), 200);
    rt.register_unit_with(|id| CountingUnit::new(id, 2));
    rt.register_unit_with(|id| CountingUnit::new(id, 2));
    rt
}

fn hold_the_tally(name: &str, result: &ExplorationResult) {
    assert!(
        result.schedules_refused <= result.schedules_truncated,
        "{name}: a refusal is one way an alternate truncates, so the \
         refused count sits inside the truncated one: refused={} truncated={}",
        result.schedules_refused,
        result.schedules_truncated,
    );
    assert!(
        result.schedules_truncated <= result.schedules.len(),
        "{name}: an alternate the search never recorded cannot have \
         truncated: truncated={} records={}",
        result.schedules_truncated,
        result.schedules.len(),
    );
    let recorded = result.schedules.iter().filter(|r| r.truncated).count();
    assert_eq!(
        result.schedules_truncated, recorded,
        "{name}: the tally and the records disagree",
    );
    // Comparing against the records detects a tally stuck at zero.
    let refused = result
        .schedules
        .iter()
        .filter(|r| r.stop.class() == StopClass::Refusal)
        .count();
    assert_eq!(
        result.schedules_refused, refused,
        "{name}: the tally counts a stop the records do not call a refusal",
    );
}

#[test]
fn both_searches_hold_the_tally_over_every_workload() {
    let config = ExplorationConfig::default();
    for (name, build) in [
        ("faults alone", baseline_faults_alone as fn() -> Runtime),
        ("an alternate faults", an_alternate_faults),
        ("an alternate is refused", an_alternate_is_refused),
        ("nothing refuses", nothing_refuses),
    ] {
        hold_the_tally(&format!("optimal/{name}"), &explore_window(build, &config));
        hold_the_tally(
            &format!("scaffold/{name}"),
            &explore_backtrack(build, &config),
        );
    }
}

#[test]
fn a_faulting_baseline_with_no_alternate_counts_neither() {
    let config = ExplorationConfig::default();
    for (name, result) in [
        ("optimal", explore_window(baseline_faults_alone, &config)),
        (
            "scaffold",
            explore_backtrack(baseline_faults_alone, &config),
        ),
    ] {
        assert!(
            result.baseline_stop.is_truncated(),
            "{name}: the premise is a baseline that stopped short",
        );
        assert!(result.schedules.is_empty(), "{name}");
        assert_eq!(result.schedules_refused, 0, "{name}");
        assert_eq!(result.schedules_truncated, 0, "{name}");
        assert!(
            result.bounds_hit,
            "{name}: the baseline still bounds the search",
        );
    }
}

#[test]
fn a_faulting_alternate_truncates_without_refusing() {
    let result = explore_window(an_alternate_faults, &ExplorationConfig::default());
    assert!(
        !result.baseline_stop.is_truncated(),
        "the premise is a baseline that finished: {}",
        result.baseline_stop,
    );
    assert!(
        !result.schedules.is_empty(),
        "the reversal is the alternate this case needs",
    );
    assert_eq!(
        result.schedules_truncated, 1,
        "the reversed order faults, so the alternate stops short",
    );
    assert_eq!(
        result.schedules_refused, 0,
        "and a guest fault is not the model declining a step",
    );
}

#[test]
fn a_refused_alternate_raises_the_refused_count() {
    let result = explore_window(an_alternate_is_refused, &ExplorationConfig::default());
    assert!(
        !result.baseline_stop.is_truncated(),
        "the premise is a baseline that finished: {}",
        result.baseline_stop,
    );
    assert!(
        !result.schedules.is_empty(),
        "the reversal is the alternate this case needs",
    );
    let refused: Vec<&cellgov_explore::ScheduleRecord> = result
        .schedules
        .iter()
        .filter(|r| r.stop.class() == StopClass::Refusal)
        .collect();
    assert!(
        !refused.is_empty(),
        "the reversed order indexes past the end of memory, so its commit is refused: {:?}",
        result
            .schedules
            .iter()
            .map(|r| r.stop.to_string())
            .collect::<Vec<_>>(),
    );
    assert_eq!(
        result.schedules_refused,
        refused.len(),
        "every refused record reaches the tally",
    );
    assert!(
        result.schedules_refused <= result.schedules_truncated,
        "a refusal is one way an alternate truncates: refused={} truncated={}",
        result.schedules_refused,
        result.schedules_truncated,
    );
}

#[test]
fn the_two_searches_agree_on_the_tally() {
    let config = ExplorationConfig::default();
    for (name, build) in [
        ("faults alone", baseline_faults_alone as fn() -> Runtime),
        ("nothing refuses", nothing_refuses),
    ] {
        let optimal = explore_window(build, &config);
        let scaffold = explore_backtrack(build, &config);
        assert_eq!(
            (optimal.schedules_refused, optimal.schedules_truncated),
            (scaffold.schedules_refused, scaffold.schedules_truncated),
            "{name}: the searches disagree on what the workload refused",
        );
    }
}

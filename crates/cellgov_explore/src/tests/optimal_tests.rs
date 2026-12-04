//! Optimal DPOR over fake-ISA runtimes.

use super::*;
use crate::classify::OutcomeClass;
use crate::fake_isa_support::{fake_isa_runtime, store_then_end};

/// Committed-memory size, in bytes, of every runtime in this file.
const MEMORY: usize = 64;
/// Per-step budget of every runtime in this file.
const BUDGET: u64 = 1;
/// Step cap of every runtime in this file.
const MAX_STEPS: usize = 200;

/// A builder of one fresh runtime for each schedule the search runs.
type Build = fn() -> Runtime;

/// `count` units that each store a distinct byte over the same four
/// bytes.
fn writers(count: u32) -> Runtime {
    let programs: Vec<_> = (0..count)
        .map(|index| store_then_end(0xA0 + index, 0))
        .collect();
    fake_isa_runtime(MEMORY, BUDGET, MAX_STEPS, &programs)
}

fn disjoint_writers(count: u32) -> Runtime {
    let programs: Vec<_> = (0..count)
        .map(|index| store_then_end(0xA0 + index, u64::from(index) * 8))
        .collect();
    fake_isa_runtime(MEMORY, BUDGET, MAX_STEPS, &programs)
}

/// `count` units that store one value over one address: the stores
/// conflict, so the classes are their orders, and every order commits
/// the same memory.
fn writers_of_one_value(count: u32) -> Runtime {
    let programs: Vec<_> = (0..count).map(|_| store_then_end(0xAA, 0)).collect();
    fake_isa_runtime(MEMORY, BUDGET, MAX_STEPS, &programs)
}

#[test]
fn two_writers_over_one_address_are_schedule_sensitive() {
    let result = explore_optimal(|| writers(2), &ExplorationConfig::default());
    assert_eq!(result.baseline_stop, StopReason::Stalled);
    assert_eq!(result.outcome, OutcomeClass::ScheduleSensitive);
}

#[test]
fn disjoint_writers_are_schedule_stable() {
    let result = explore_optimal(|| disjoint_writers(2), &ExplorationConfig::default());
    assert_eq!(result.outcome, OutcomeClass::ScheduleStable);
    assert!(!result.bounds_hit);
}

/// Each row is a workload name, its builder, and its class count.
///
/// Every step other than a store is local, so `n` conflicting stores
/// give `n!` classes and disjoint stores give one.
const CLASS_COUNT_CASES: &[(&str, Build, Option<usize>)] = &[
    ("two conflicting stores, 2! orders", || writers(2), Some(2)),
    (
        "three conflicting stores, 3! orders",
        || writers(3),
        Some(6),
    ),
    (
        "four conflicting stores, 4! orders",
        || writers(4),
        Some(24),
    ),
    (
        "three disjoint stores, one class",
        || disjoint_writers(3),
        Some(1),
    ),
];

#[test]
fn classes_explored_per_workload() {
    for &(name, build, classes) in CLASS_COUNT_CASES {
        let result = explore_optimal(build, &ExplorationConfig::default());
        assert_eq!(result.classes_explored, classes, "{name}: classes explored");
    }
}

#[test]
fn a_step_bound_reports_no_class_count() {
    let config = ExplorationConfig {
        max_schedules: 256,
        max_steps_per_run: 2,
    };
    let result = explore_optimal(|| writers(2), &config);
    assert_eq!(result.baseline_stop, StopReason::StepBound);
    assert_eq!(result.classes_explored, None);
    assert_eq!(result.outcome, OutcomeClass::Inconclusive);
    assert!(result.bounds_hit);
}

/// Each row is a workload name, its builder, and its outcome when the
/// class bound stops the search.
///
/// A divergence the search reached stands whatever the bound withheld;
/// with no divergence reached, the outcome is inconclusive.
const CLASS_BOUND_CASES: &[(&str, Build, OutcomeClass)] = &[
    (
        "four writers of distinct values",
        || writers(4),
        OutcomeClass::ScheduleSensitive,
    ),
    (
        "three writers of one value",
        || writers_of_one_value(3),
        OutcomeClass::Inconclusive,
    ),
];

#[test]
fn a_class_bound_reports_no_class_count() {
    let config = ExplorationConfig {
        max_schedules: 2,
        max_steps_per_run: 10_000,
    };
    for &(name, build, outcome) in CLASS_BOUND_CASES {
        let result = explore_optimal(build, &config);
        assert_eq!(result.classes_explored, None, "{name}: classes explored");
        assert!(
            result.bounds_hit,
            "{name}: the class bound must stop the search"
        );
        assert_eq!(result.outcome, outcome, "{name}: outcome");
    }
}

#[test]
fn conflicting_writers_of_one_value_are_schedule_stable() {
    let result = explore_optimal(|| writers_of_one_value(3), &ExplorationConfig::default());
    assert_eq!(result.classes_explored, Some(6));
    assert_eq!(result.outcome, OutcomeClass::ScheduleStable);
}

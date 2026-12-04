//! Regression tests pinning the classification of known workloads.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: .unwrap() panics on unexpected failure are the right behavior"
)]

use crate::support::{store_then_end, writers_runtime};
use cellgov_core::Runtime;
use cellgov_exec::fake_isa::{FakeIsaUnit, FakeOp};
use cellgov_explore::{explore, ExplorationConfig, OutcomeClass};
use cellgov_mem::GuestMemory;
use cellgov_time::Budget;

fn default_config() -> ExplorationConfig {
    ExplorationConfig::default()
}

#[test]
fn regression_disjoint_writes_stable() {
    let result = explore(
        || writers_runtime(&[(0xAA, 0), (0xBB, 8)]),
        &default_config(),
    );
    let r = result.expect("branching points exist");
    assert_eq!(
        r.outcome,
        OutcomeClass::ScheduleStable,
        "disjoint writes must remain schedule-stable"
    );
}

#[test]
fn regression_three_disjoint_writers_stable() {
    let result = explore(
        || writers_runtime(&[(0xAA, 0), (0xBB, 8), (0xCC, 16)]),
        &default_config(),
    );
    let r = result.expect("branching points exist");
    assert_eq!(
        r.outcome,
        OutcomeClass::ScheduleStable,
        "three disjoint writers must remain schedule-stable"
    );
}

#[test]
fn regression_overlapping_writes_sensitive() {
    let result = explore(
        || writers_runtime(&[(0xAA, 0), (0xBB, 0)]),
        &default_config(),
    );
    let r = result.expect("branching points exist");
    assert_eq!(
        r.outcome,
        OutcomeClass::ScheduleSensitive,
        "overlapping writes must remain schedule-sensitive"
    );
}

#[test]
fn regression_three_overlapping_writers_sensitive() {
    let result = explore(
        || writers_runtime(&[(0xAA, 0), (0xBB, 0), (0xCC, 0)]),
        &default_config(),
    );
    let r = result.expect("branching points exist");
    assert_eq!(
        r.outcome,
        OutcomeClass::ScheduleSensitive,
        "three overlapping writers must remain schedule-sensitive"
    );
}

#[test]
fn regression_single_unit_no_branching() {
    let result = explore(
        || {
            let mem = GuestMemory::new(64);
            let mut rt = Runtime::new(mem, Budget::new(100), 100);
            rt.register_unit_with(|id| FakeIsaUnit::new(id, vec![FakeOp::End]));
            rt
        },
        &default_config(),
    );
    assert!(
        result.is_none(),
        "single unit must produce no branching points"
    );
}

#[test]
fn regression_disjoint_writers_cost_one_execution() {
    let result = explore(
        || writers_runtime(&[(0xAA, 0), (0xBB, 8)]),
        &default_config(),
    );
    let r = result.expect("branching points exist");
    assert_eq!(
        r.classes_explored,
        Some(1),
        "disjoint writers race over nothing, so every schedule is one class"
    );
    assert!(
        r.schedules.is_empty(),
        "one class costs one execution, and the baseline is it"
    );
}

#[test]
fn regression_overlapping_writers_not_pruned() {
    let result = explore(
        || writers_runtime(&[(0xAA, 0), (0xBB, 0)]),
        &default_config(),
    );
    let r = result.expect("branching points exist");
    assert_eq!(
        r.schedules_pruned, 0,
        "overlapping writers must not be pruned"
    );
    assert!(
        !r.schedules.is_empty(),
        "overlapping writers should have explored alternates"
    );
}

fn build_rsx_runtime() -> Runtime {
    use cellgov_mem::{PageSize, Region};
    let regions = vec![
        Region::new(0, 0x1000, "flat", PageSize::Page4K),
        Region::new(0xC000_0000, 0x1000, "rsx", PageSize::Page64K),
    ];
    let mem = GuestMemory::from_regions(regions).expect("non-overlapping regions");
    let mut rt = Runtime::new(mem, Budget::new(100), 100);
    rt.set_rsx_mirror_writes(true);
    rt
}

#[test]
fn regression_rsx_put_write_stable_vs_disjoint_write() {
    let result = explore(
        || {
            let mut rt = build_rsx_runtime();
            rt.register_unit_with(|id| FakeIsaUnit::new(id, store_then_end(0xAB, 0xC000_0040)));
            rt.register_unit_with(|id| FakeIsaUnit::new(id, store_then_end(0xCD, 0x10)));
            rt
        },
        &default_config(),
    );
    let r = result.expect("branching points exist");
    assert_eq!(
        r.outcome,
        OutcomeClass::ScheduleStable,
        "put-pointer write + disjoint write must remain schedule-stable"
    );
}

#[test]
fn regression_rsx_two_writers_to_same_control_slot_sensitive() {
    let result = explore(
        || {
            let mut rt = build_rsx_runtime();
            rt.register_unit_with(|id| FakeIsaUnit::new(id, store_then_end(0xAB, 0xC000_0040)));
            rt.register_unit_with(|id| FakeIsaUnit::new(id, store_then_end(0xCD, 0xC000_0040)));
            rt
        },
        &default_config(),
    );
    let r = result.expect("branching points exist");
    assert_eq!(
        r.outcome,
        OutcomeClass::ScheduleSensitive,
        "two writers to the same RSX control slot must be schedule-sensitive"
    );
}

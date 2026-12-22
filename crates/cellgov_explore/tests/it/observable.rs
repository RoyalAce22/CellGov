//! Declared regions add an oracle comparison. The verdict still uses committed memory across all address spaces and SPU local stores.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::{AddressSpaceId, Runtime};
use cellgov_explore::{
    explore_window, explore_with_regions, ExplorationConfig, ExplorationResult, MemoryRegionSpec,
    OutcomeClass,
};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_testkit::world::{CountingUnit, DmaSubmitter, WritingUnit};
use cellgov_time::Budget;

const STEP_CAP: usize = 200;

fn destination() -> ByteRange {
    ByteRange::new(GuestAddr::new(128), 4).unwrap()
}

/// The transfer can land at tick 39. The last store starts at tick 42.
/// A counter can hold the landing back until after that store.
fn workload() -> Runtime {
    let src = ByteRange::new(GuestAddr::new(0), 4).unwrap();
    let mut rt = Runtime::new(GuestMemory::new(256), Budget::new(7), STEP_CAP);
    rt.register_unit_with(|id| {
        DmaSubmitter::new(id, src, destination(), vec![0xde, 0xad, 0xbe, 0xef])
    });
    rt.register_unit_with(|id| WritingUnit::new(id, 7, destination()));
    rt.register_unit_with(|id| CountingUnit::new(id, 8));
    rt
}

fn config() -> ExplorationConfig {
    ExplorationConfig {
        max_schedules: 1_000,
        max_steps_per_run: 10_000,
    }
}

/// Whole-result equality detects changes in schedules or hashes that leave the verdict equal.
fn exploration_with(regions: &[MemoryRegionSpec]) -> ExplorationResult {
    explore_with_regions(workload, &config(), regions)
        .expect("the workload holds a branching point")
        .exploration
}

#[test]
fn the_workload_is_schedule_sensitive_on_the_whole_memory() {
    let result = explore_window(workload, &config());
    assert_eq!(result.outcome, OutcomeClass::ScheduleSensitive);
}

#[test]
fn no_declared_region_gives_the_whole_memory_verdict() {
    assert_eq!(exploration_with(&[]), explore_window(workload, &config()));
}

#[test]
fn a_region_clear_of_the_divergence_leaves_the_verdict_sensitive() {
    let source_only = MemoryRegionSpec {
        name: "source".into(),
        space: AddressSpaceId::BOOT,
        addr: 0,
        size: 4,
    };
    let r = exploration_with(&[source_only]);
    assert_eq!(r.outcome, OutcomeClass::ScheduleSensitive);
    assert_eq!(r, explore_window(workload, &config()));
}

#[test]
fn an_unresolved_region_leaves_the_verdict_alone() {
    let nowhere = MemoryRegionSpec {
        name: "nowhere".into(),
        space: AddressSpaceId::new(7),
        addr: 0,
        size: 4,
    };
    let r = explore_with_regions(workload, &config(), &[nowhere])
        .expect("the workload holds a branching point");
    assert!(
        r.baseline.regions.iter().all(|region| !region.resolved),
        "the premise: the region resolves in no run",
    );
    assert_eq!(r.exploration.outcome, OutcomeClass::ScheduleSensitive);
    assert_eq!(r.exploration, explore_window(workload, &config()));
}

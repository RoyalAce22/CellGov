//! The choice tree can reach two final memories because only the transfer destination is written twice.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use crate::timer_deadline::runnable_after_of;
use cellgov_core::Runtime;
use cellgov_event::UnitId;
use cellgov_explore::config::ExplorationConfig;
use cellgov_explore::explorer::explore_window;
use cellgov_explore::prescribed::PrescribedScheduler;
use cellgov_explore::util::run_to_stall;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_testkit::world::{CountingUnit, DmaSubmitter, WritingUnit};
use cellgov_time::Budget;
use std::collections::BTreeSet;

const STEP_CAP: usize = 200;
/// The full workload takes 17 steps. This prefix can reach both outcomes: the second needs seven writer steps before the counter.
const DEPTH: usize = 8;

/// Budget 7 and latency 32 place the landing at tick 39, between the writer's starts at ticks 35 and 42.
/// The last store comes first only if the counter holds the landing back.
const LATENCY: u64 = 32;
const BUDGET: u64 = 7;

fn destination() -> ByteRange {
    ByteRange::new(GuestAddr::new(128), 4).unwrap()
}

fn workload() -> Runtime {
    assert_eq!(
        cellgov_core::DEFAULT_DMA_LATENCY_TICKS.raw(),
        LATENCY,
        "the workspace latency is what puts the landing between the writer's stores",
    );
    let src = ByteRange::new(GuestAddr::new(0), 4).unwrap();
    let mut rt = Runtime::new(GuestMemory::new(256), Budget::new(BUDGET), STEP_CAP);
    rt.register_unit_with(|id| {
        DmaSubmitter::new(id, src, destination(), vec![0xde, 0xad, 0xbe, 0xef])
    });
    rt.register_unit_with(|id| WritingUnit::new(id, 7, destination()));
    rt.register_unit_with(|id| CountingUnit::new(id, 8));
    rt
}

/// The committed memory a schedule forced through `prefix` reaches.
///
/// # Panics
///
/// Panics when a forced schedule stops short of a maximal execution.
fn run_prefix(prefix: &[UnitId]) -> u64 {
    let mut rt = workload();
    rt.set_scheduler(PrescribedScheduler::new(
        prefix.iter().copied().map(Some).collect(),
    ));
    let stop = run_to_stall(&mut rt, STEP_CAP);
    assert!(
        !stop.is_truncated(),
        "the schedule through {prefix:?} stopped short: {stop}",
    );
    rt.committed_memory_hash()
}

/// Every committed memory the choice tree reaches down to `DEPTH`,
/// each branch then run out under the lowest-clock fallback.
fn every_reachable_memory() -> BTreeSet<u64> {
    fn walk(prefix: &mut Vec<UnitId>, depth: usize, seen: &mut BTreeSet<u64>) {
        let runnable = runnable_after_of(workload, prefix);
        if depth == 0 || runnable.is_empty() {
            seen.insert(run_prefix(prefix));
            return;
        }
        for unit in runnable {
            prefix.push(unit);
            walk(prefix, depth - 1, seen);
            prefix.pop();
        }
    }
    let mut seen = BTreeSet::new();
    walk(&mut Vec::new(), DEPTH, &mut seen);
    seen
}

fn memories_the_search_reaches() -> (BTreeSet<u64>, Option<usize>, usize, bool) {
    let result = explore_window(
        workload,
        &ExplorationConfig {
            max_schedules: 100_000,
            max_steps_per_run: 10_000,
        },
    );
    let mut reached = BTreeSet::new();
    if !result.baseline_stop.is_truncated() {
        reached.insert(result.baseline_hash);
    }
    for record in &result.schedules {
        if !record.truncated {
            reached.insert(record.memory_hash);
        }
    }
    (
        reached,
        result.classes_explored,
        result.reversals_dropped,
        result.bounds_hit,
    )
}

#[test]
fn two_committed_memories_are_reachable() {
    assert_eq!(
        every_reachable_memory().len(),
        2,
        "the order of the writer's last store against the landing decides the outcome",
    );
}

#[test]
fn the_search_answers_for_every_reachable_memory() {
    let reachable = every_reachable_memory();
    let (reached, classes, dropped, bounds_hit) = memories_the_search_reaches();

    assert!(
        !bounds_hit,
        "no bound stopped the search, so what it reached is what it covers",
    );
    assert_eq!(
        reached, reachable,
        "the search answers for every committed memory a schedule can reach",
    );
    assert_eq!(
        reached.len(),
        2,
        "and the workload really does reach two, so this is not vacuous",
    );
    assert_eq!(
        classes, None,
        "a dropped reversal withdraws the class count for the whole run",
    );
    // An empty class count also occurs at a bound. Count drops once per lost sequence per frame.
    assert_eq!(
        dropped, 14_426,
        "the branches this workload's depths could not deliver",
    );
}

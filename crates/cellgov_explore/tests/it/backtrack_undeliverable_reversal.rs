//! The backtrack search counts undeliverable reversals.
//! In `warp_then_contend`, the earlier event has only one runnable unit, so the fallback set is empty.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use crate::dropped_reversals::warp_then_contend;
use cellgov_explore::{explore_backtrack, explore_optimal, ExplorationConfig};

fn run(config_cap: usize) -> cellgov_explore::ExplorationResult {
    explore_backtrack(
        warp_then_contend,
        &ExplorationConfig {
            max_schedules: config_cap,
            max_steps_per_run: 10_000,
        },
    )
}

#[test]
fn the_baseline_runs_itself_out() {
    let result = run(1_000);
    assert!(
        !result.baseline_stop.is_truncated(),
        "the baseline has to reach the end for the search to owe anything: {}",
        result.baseline_stop,
    );
    assert!(
        !result.bounds_hit,
        "no bound stopped this search: it ran out of candidates",
    );
}

#[test]
fn a_race_that_reaches_no_candidate_is_counted() {
    let result = run(1_000);
    assert!(
        result.reversals_dropped > 0,
        "a point that ran the only runnable unit owes a reversal it cannot \
         deliver, and the count is what says so",
    );
    assert!(
        !result.schedules.is_empty(),
        "the count is only worth reading beside the schedules it ran",
    );
}

#[test]
fn the_count_names_reversals_rather_than_walks() {
    // A replay can encounter the same undeliverable race again, so the count is per reversal.
    let result = run(1_000);
    assert_eq!(
        result.schedules.len(),
        43,
        "the premise: the search re-walks its races across many replays",
    );
    assert_eq!(
        result.reversals_dropped, 5,
        "one per distinct prefix and race, not one per walk",
    );
}

#[test]
fn the_optimal_search_still_drops_and_counts_the_same() {
    let result = explore_optimal(
        warp_then_contend,
        &ExplorationConfig {
            max_schedules: 1_000,
            max_steps_per_run: 10_000,
        },
    );
    assert_eq!(
        result.reversals_dropped, 2,
        "the optimal search drops the same two reversals it did before",
    );
    assert_eq!(
        result.schedules.len(),
        1,
        "and records the one schedule it did before",
    );
}

//! The two searches over one workload, in one process.
//!
//! The optimal search carries the sequence each race asks for and runs
//! one execution per equivalence class
//! [Abdulla2017 p:42:30 s:Theorem 7.11]. The backtrack-set search
//! reverses each race on its own and can reach one class more than
//! once. Both reach the same set of final memory hashes, which is the
//! property a reduction can silently lose. They are free to disagree on
//! how many executions it cost.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use crate::support::{fake_isa_runtime, store_then_end};
use cellgov_core::Runtime;
use cellgov_exec::fake_isa::FakeOp;
use cellgov_explore::{explore_backtrack, explore_window, ExplorationConfig, ExplorationResult};
use cellgov_testkit::fixtures;
use std::collections::BTreeSet;

/// Collects final memory hashes. A truncated run contributes no hash because it covered only a prefix.
fn outcomes(result: &ExplorationResult) -> BTreeSet<u64> {
    let mut set = BTreeSet::new();
    if !result.baseline_stop.is_truncated() {
        set.insert(result.baseline_hash);
    }
    for record in &result.schedules {
        if !record.truncated {
            set.insert(record.memory_hash);
        }
    }
    set
}

/// Both searches must reach `expected` hashes.
/// Equality alone could hide a shared truncation or a reduction that leaves only the baseline.
fn agree_on(name: &str, expected: usize, make_runtime: fn() -> Runtime) -> (usize, usize) {
    let config = ExplorationConfig::default();
    let enumerated = explore_window(make_runtime, &config);
    let backtracked = explore_backtrack(make_runtime, &config);
    let reached = outcomes(&backtracked);
    assert_eq!(
        outcomes(&enumerated),
        reached,
        "{name}: the two searches reach different final memory hashes",
    );
    assert_eq!(
        reached.len(),
        expected,
        "{name}: the searches agree on a different number of final memory hashes",
    );
    assert_eq!(
        enumerated.outcome, backtracked.outcome,
        "{name}: the two searches classify the workload differently",
    );
    let (optimal, scaffold) = (
        enumerated.schedules.len() + 1,
        backtracked.schedules.len() + 1,
    );
    assert!(
        optimal <= scaffold,
        "{name}: the optimal search runs no more executions than the scaffold",
    );
    (optimal, scaffold)
}

fn fake_isa_program(units: &[Vec<FakeOp>]) -> Runtime {
    fake_isa_runtime(64, 1, 200, units)
}

fn two_writers_one_address() -> Runtime {
    fake_isa_program(&[store_then_end(0xAA, 0), store_then_end(0xBB, 0)])
}

fn three_writers_one_address() -> Runtime {
    fake_isa_program(&[
        store_then_end(0xAA, 0),
        store_then_end(0xBB, 0),
        store_then_end(0xCC, 0),
    ])
}

fn two_writers_disjoint() -> Runtime {
    fake_isa_program(&[store_then_end(0xAA, 0), store_then_end(0xBB, 8)])
}

fn reader_and_writer() -> Runtime {
    fake_isa_program(&[
        store_then_end(0xAA, 0),
        vec![
            FakeOp::SharedLoad { addr: 0, len: 4 },
            FakeOp::SharedStore { addr: 8, len: 4 },
            FakeOp::End,
        ],
    ])
}

#[test]
fn the_two_searches_agree_on_the_fake_isa_workloads() {
    agree_on("two writers, one address", 2, two_writers_one_address);
    agree_on("three writers, one address", 3, three_writers_one_address);
    agree_on("two writers, disjoint", 1, two_writers_disjoint);
    agree_on("reader and writer", 2, reader_and_writer);
}

#[test]
fn the_two_searches_agree_on_the_testkit_fixtures() {
    // The two racing fixtures store the same values in every order, so they cannot detect a missing outcome.
    agree_on("round robin", 1, || {
        fixtures::round_robin_fairness_scenario(3, 3).build_runtime()
    });
    agree_on("dma block unblock", 1, || {
        fixtures::dma_block_unblock_scenario().build_runtime()
    });
    agree_on("mailbox send", 1, || {
        fixtures::mailbox_send_scenario(2).build_runtime()
    });
    agree_on("signal update", 1, || {
        fixtures::signal_update_scenario(2).build_runtime()
    });
    agree_on("fake isa", 1, || {
        fixtures::fake_isa_scenario().build_runtime()
    });

    let (enumerated, backtracked) = agree_on("write conflict", 1, || {
        fixtures::write_conflict_scenario(3).build_runtime()
    });
    assert!(
        enumerated > 1 && backtracked > 1,
        "write conflict: both searches replay off the fixture's race \
         ({enumerated} and {backtracked} executions)",
    );

    let (enumerated, backtracked) = agree_on("mailbox roundtrip", 1, || {
        fixtures::mailbox_roundtrip_scenario(7).build_runtime()
    });
    assert!(
        enumerated > 1 && backtracked > 1,
        "mailbox roundtrip: both searches replay off the fixture's race \
         ({enumerated} and {backtracked} executions)",
    );
}

#[test]
fn the_cost_of_three_writers_is_recorded() {
    // Only the three stores touch shared state, so their six permutations reach three last-writer outcomes.
    let (enumerated, backtracked) = agree_on("three writers", 3, three_writers_one_address);
    assert_eq!(
        (enumerated, backtracked),
        (6, 10),
        "the optimal search costs one execution per class; the scaffold costs more",
    );
}

/// Four conflicting stores produce six classes and two final values.
/// The twelve steps exceed the cap of four.
fn longer_than_the_cap() -> Runtime {
    let programs: Vec<Vec<FakeOp>> = (0..2u32)
        .map(|value| {
            vec![
                FakeOp::LoadImm(0xA0 + value),
                FakeOp::SharedStore { addr: 0, len: 4 },
                FakeOp::LoadImm(0xB0 + value),
                FakeOp::SharedStore { addr: 0, len: 4 },
                FakeOp::LoadImm(0xC0 + value),
                FakeOp::End,
            ]
        })
        .collect();
    fake_isa_runtime(64, 1, 400, &programs)
}

#[test]
fn both_searches_truncate_a_baseline_at_the_same_step() {
    let config = ExplorationConfig {
        max_schedules: 256,
        max_steps_per_run: 4,
    };
    let enumerated = explore_window(longer_than_the_cap, &config);
    let backtracked = explore_backtrack(longer_than_the_cap, &config);

    assert_eq!(
        enumerated.baseline_stop,
        cellgov_explore::util::StopReason::StepBound,
        "the cap is below the workload, so the optimal search meets it",
    );
    assert_eq!(
        backtracked.baseline_stop, enumerated.baseline_stop,
        "the two searches stop their baselines for the same reason",
    );
    assert_eq!(
        backtracked.baseline_steps, enumerated.baseline_steps,
        "and at the same step, so the bound has one origin",
    );
    assert_eq!(
        enumerated.baseline_steps, config.max_steps_per_run,
        "counted from step 0, not from a branching point",
    );
}

#[test]
fn a_capped_workload_leaves_both_searches_answering_for_nothing() {
    let config = ExplorationConfig {
        max_schedules: 256,
        max_steps_per_run: 4,
    };
    let enumerated = explore_window(longer_than_the_cap, &config);
    let backtracked = explore_backtrack(longer_than_the_cap, &config);
    assert_eq!(outcomes(&enumerated), outcomes(&backtracked));
    assert!(outcomes(&enumerated).is_empty());
    assert!(enumerated.bounds_hit && backtracked.bounds_hit);
}

#[test]
fn the_same_workload_within_the_cap_reaches_the_same_hashes() {
    let (optimal_cost, scaffold_cost) =
        agree_on("two stores each, within the cap", 2, longer_than_the_cap);
    assert_eq!(
        optimal_cost, 6,
        "one execution per order of the four shared stores",
    );
    assert!(
        optimal_cost < scaffold_cost,
        "the scaffold reverses each race on its own, so it costs more ({scaffold_cost})",
    );
}

#[test]
fn the_two_searches_agree_where_the_order_decides_the_outcome() {
    // Among these testkit fixtures only `store_order_scenario` reaches two hashes and can detect a lost outcome.
    let (optimal, scaffold) = agree_on("store order, two steps each", 2, || {
        fixtures::store_order_scenario(2).build_runtime()
    });
    assert_eq!(
        optimal, 6,
        "six orders of the four stores, one execution each",
    );
    assert!(
        optimal < scaffold,
        "the scaffold reaches the same two outcomes for more ({scaffold})",
    );
}

#[test]
fn a_replay_that_outruns_the_baseline_truncates_in_both_searches() {
    // Both drivers check the cap before the step that detects the stall. The alternate polls before the writer commits.
    let config = ExplorationConfig {
        max_schedules: 256,
        max_steps_per_run: 4,
    };
    let make = || fixtures::schedule_dependent_length_scenario(8).build_runtime();
    let enumerated = explore_window(make, &config);
    let backtracked = explore_backtrack(make, &config);

    for (name, result) in [("optimal", &enumerated), ("scaffold", &backtracked)] {
        assert_eq!(
            result.baseline_stop,
            cellgov_explore::util::StopReason::Stalled,
            "{name}: the baseline releases the poller and runs itself out",
        );
        assert!(
            result.baseline_steps < config.max_steps_per_run,
            "{name}: the baseline fits inside the cap ({} steps)",
            result.baseline_steps,
        );
        assert_eq!(
            result.schedules_truncated, 1,
            "{name}: the order that polls before the write needs the whole cap",
        );
        // The stop reason distinguishes a step cap from a refusal or fault, which also truncate the run.
        let stops: Vec<_> = result
            .schedules
            .iter()
            .filter(|record| record.truncated)
            .map(|record| record.stop)
            .collect();
        assert_eq!(
            stops,
            vec![cellgov_explore::util::StopReason::StepBound],
            "{name}: the cap stopped the replay, not a refusal",
        );
        assert!(result.bounds_hit, "{name}");
    }
}

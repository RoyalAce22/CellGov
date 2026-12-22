//! The counter-and-writers workload from [Nguyen2018 p:2 s:1].
//!
//! Facts: `dpor.counterexample.source_dpor_growth`.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::Runtime;
use cellgov_exec::fake_isa::{FakeIsaUnit, FakeOp};
use cellgov_explore::{explore_backtrack, explore_optimal, ExplorationConfig};
use cellgov_mem::GuestMemory;
use cellgov_time::Budget;

const COUNTER: u64 = 0;
/// Writer `k` uses `WRITERS + k * STRIDE`.
const WRITERS: u64 = 64;
const STRIDE: u64 = 8;

/// The figure's program for `n` writers.
fn entangled(n: u32) -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(512), Budget::new(1), 400);
    for index in 0..n {
        rt.register_unit_with(|id| {
            FakeIsaUnit::new(
                id,
                vec![
                    FakeOp::LoadImm(7 + index),
                    FakeOp::SharedStore {
                        addr: WRITERS + u64::from(index) * STRIDE,
                        len: 4,
                    },
                    FakeOp::End,
                ],
            )
        });
    }
    let counter: Vec<FakeOp> = (1..n)
        .flat_map(|value| {
            [
                FakeOp::LoadImm(value),
                FakeOp::SharedStore {
                    addr: COUNTER,
                    len: 4,
                },
            ]
        })
        .chain([FakeOp::End])
        .collect();
    rt.register_unit_with(|id| FakeIsaUnit::new(id, counter.clone()));
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(
            id,
            vec![
                FakeOp::SharedLoad {
                    addr: COUNTER,
                    len: 4,
                },
                FakeOp::SharedStoreIndexed {
                    base: WRITERS,
                    stride: STRIDE,
                    len: 4,
                },
                FakeOp::End,
            ],
        )
    });
    rt
}

fn cost(n: u32) -> (usize, usize) {
    let config = ExplorationConfig {
        max_schedules: 100_000,
        max_steps_per_run: 10_000,
    };
    let optimal = explore_optimal(|| entangled(n), &config);
    let scaffold = explore_backtrack(|| entangled(n), &config);
    assert!(
        !optimal.bounds_hit,
        "n={n}: the optimal search covered every class",
    );
    (optimal.schedules.len() + 1, scaffold.schedules.len() + 1)
}

/// [Nguyen2018 p:2 s:1].
#[test]
fn the_optimal_search_costs_the_published_class_count() {
    // The paper gives the program `2n` classes, six for three writers.
    for n in 2..=5 {
        let (optimal, _) = cost(n);
        assert_eq!(
            optimal,
            2 * n as usize,
            "n={n}: the program has 2n classes and the search runs one execution each",
        );
    }
}

#[test]
fn the_scaffold_costs_more_than_the_optimal_search_on_every_size() {
    // The local backtrack-set search deduplicates pending prefixes, so this fixture costs `7n` executions.
    let mut optimal_costs = Vec::new();
    let mut scaffold_costs = Vec::new();
    for n in 2..=5 {
        let (optimal, scaffold) = cost(n);
        assert!(
            scaffold > optimal,
            "n={n}: the scaffold explores more than one execution per class",
        );
        optimal_costs.push(optimal);
        scaffold_costs.push(scaffold);
    }
    assert_eq!(optimal_costs, vec![4, 6, 8, 10]);
    assert_eq!(scaffold_costs, vec![7, 14, 21, 28]);
}

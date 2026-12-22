//! `choose` drops reversals that name a parked unit at a depth with one runnable unit.
//! `warp_two_wakes.rs` covers the separate choice that a warp can produce.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::Runtime;
use cellgov_exec::fake_isa::{FakeIsaUnit, FakeOp};
use cellgov_exec::UnitStatus;
use cellgov_explore::{explore_optimal, ExplorationConfig};
use cellgov_mem::GuestMemory;
use cellgov_time::Budget;

const SHARED: u64 = 0;

const DMA_SRC: u64 = 64;
const DMA_DST: u64 = 128;

/// DMA completion starts the first write, which releases two writers.
/// The later wait took the only runnable unit, so its reversal names a parked unit.
pub(crate) fn warp_then_contend() -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(256), Budget::new(1), 400);
    rt.register_unit_with(|id| {
        FakeIsaUnit::new(
            id,
            vec![
                FakeOp::DmaPut {
                    src: DMA_SRC,
                    dst: DMA_DST,
                    len: 4,
                },
                FakeOp::Barrier { barrier: 0 },
                FakeOp::SharedStore {
                    addr: SHARED,
                    len: 4,
                },
                FakeOp::Wake { unit: 1 },
                FakeOp::Wake { unit: 2 },
                FakeOp::End,
            ],
        )
    });
    for index in 1..=2u64 {
        rt.register_unit_with(|id| {
            FakeIsaUnit::new(
                id,
                vec![
                    FakeOp::Barrier { barrier: index },
                    FakeOp::LoadImm(0xC0 + index as u32),
                    FakeOp::SharedStore {
                        addr: SHARED,
                        len: 4,
                    },
                    FakeOp::End,
                ],
            )
        });
    }
    rt
}

#[test]
fn a_depth_holds_one_runnable_unit_with_the_rest_parked() {
    // A parked count distinguishes this depth from one left alone after other units finish.
    // Both counts precede the step and exclude a warp.
    let mut rt = warp_then_contend();
    let mut singleton_depths = 0usize;
    for _ in 0..64 {
        let registry = rt.registry();
        let mut runnable = 0usize;
        let mut parked = 0usize;
        for id in registry.ids() {
            match registry.effective_status(id) {
                Some(UnitStatus::Runnable) => runnable += 1,
                Some(UnitStatus::Blocked) => parked += 1,
                Some(UnitStatus::Faulted | UnitStatus::Finished | UnitStatus::Suspended) | None => {
                }
            }
        }
        let alone = runnable == 1 && parked == 2;
        let Ok(mut step) = rt.step() else { break };
        if alone {
            singleton_depths += 1;
        }
        rt.commit_step(&mut step)
            .expect("no step of this workload refuses its commit");
    }
    assert!(
        singleton_depths > 0,
        "no depth ran its only runnable unit with the other two parked, so no \
         branch here names a unit that cannot run",
    );
}

#[test]
fn a_depth_with_one_runnable_unit_drops_what_it_cannot_deliver() {
    let cap = 1_000;
    let result = explore_optimal(
        warp_then_contend,
        &ExplorationConfig {
            max_schedules: cap,
            max_steps_per_run: 10_000,
        },
    );
    assert!(
        !result.baseline_stop.is_truncated(),
        "the baseline has to reach the end for the search to owe anything: {}",
        result.baseline_stop,
    );
    assert!(
        result.schedules.len() < cap,
        "the search ran to its cap, which is what a depth re-arming a branch it \
         cannot take looks like",
    );
    assert!(
        !result.bounds_hit,
        "no bound stopped this search: it ran out of branches",
    );

    assert!(
        result.schedules.len() < 32,
        "the search owed a handful of reversals, not a runaway: {} records",
        result.schedules.len(),
    );

    assert_eq!(
        result.classes_explored, None,
        "a reversal the search dropped is cover it cannot claim",
    );
    // Drops and a schedule bound both suppress the class total.
    assert!(
        result.reversals_dropped > 0,
        "the depth dropped a branch, and the count is what says so",
    );
}

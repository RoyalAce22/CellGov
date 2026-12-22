//! A wake enables only its named unit, so wakes and waits on different units are independent.
//! Pairing every wake with every wait creates false conflicts and unreachable reversals.
//! The search drops those reversals, and one drop withdraws the class count.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::Runtime;
use cellgov_effects::{Effect, WaitTarget};
use cellgov_event::UnitId;
use cellgov_exec::fake_isa::{FakeIsaUnit, FakeOp};
use cellgov_explore::{explore_optimal, ExplorationConfig, StepFootprint};
use cellgov_mem::GuestMemory;
use cellgov_sync::{BarrierId, MailboxId};
use cellgov_time::Budget;

fn one_waker_many_waiters(waiters: u64) -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(256), Budget::new(1), 400);
    // Lower waiter IDs make the baseline park them first. A wake sent before a waiter parks is lost.
    for index in 0..waiters {
        rt.register_unit_with(|id| {
            FakeIsaUnit::new(
                id,
                vec![
                    FakeOp::Barrier { barrier: index },
                    FakeOp::LoadImm(0xB0 + index as u32),
                    FakeOp::SharedStore {
                        addr: index * 8,
                        len: 4,
                    },
                    FakeOp::End,
                ],
            )
        });
    }
    let waker: Vec<FakeOp> = (0..waiters)
        .map(|index| FakeOp::Wake { unit: index })
        .chain([FakeOp::End])
        .collect();
    rt.register_unit_with(|id| FakeIsaUnit::new(id, waker.clone()));
    rt
}

fn measure(waiters: u64) -> (usize, Option<usize>) {
    let result = explore_optimal(
        || one_waker_many_waiters(waiters),
        &ExplorationConfig {
            max_schedules: 100_000,
            max_steps_per_run: 10_000,
        },
    );
    (result.schedules.len() + 1, result.classes_explored)
}

#[test]
fn the_narrowed_rule_covers_every_class_it_explores() {
    // Each waiter independently chooses whether to park before its wake, so `n` waiters give `2^n` classes.
    let measured: Vec<(usize, Option<usize>)> = (1..=4).map(measure).collect();
    assert_eq!(
        measured,
        vec![(2, Some(2)), (4, Some(4)), (8, Some(8)), (16, Some(16))],
    );
}

fn blanket(wake: &StepFootprint, wait: &StepFootprint) -> bool {
    let waits_on_anything = !wait.wait_mailboxes.is_empty()
        || !wait.wait_signals.is_empty()
        || !wait.wait_barriers.is_empty();
    !wake.wake_targets.is_empty() && waits_on_anything
}

#[test]
fn the_narrowing_drops_every_pair_but_the_one_the_wake_names() {
    let woken = UnitId::new(1);
    let wake = StepFootprint::from_effects(&[Effect::WakeUnit {
        target: woken,
        source: UnitId::new(0),
    }]);
    let mut dropped = 0;
    for raw in 1..=4 {
        let waiter = UnitId::new(raw);
        let wait = StepFootprint::from_effects(&[Effect::WaitOnEvent {
            target: WaitTarget::Barrier(BarrierId::new(raw)),
            source: waiter,
        }]);
        assert!(
            blanket(&wake, &wait),
            "the rule this replaced paired every one of these",
        );
        if waiter == woken {
            assert!(wake.conflicts(&wait), "the pair the wake names survives");
        } else {
            assert!(!wake.conflicts(&wait));
            dropped += 1;
        }
    }
    assert_eq!(dropped, 3, "one waiter of four is the one the wake names");
}

#[test]
fn a_wake_conflicts_with_the_receive_attempt_that_parks_the_same_unit() {
    // An empty receive parks the unit, and a later send does not wake it. The named wake and receive therefore conflict: their order determines whether the unit ends runnable or remains parked without another wake source.
    let receiver = UnitId::new(1);
    let wake = StepFootprint::from_effects(&[Effect::WakeUnit {
        target: receiver,
        source: UnitId::new(0),
    }]);
    let receive = StepFootprint::from_effects(&[Effect::MailboxReceiveAttempt {
        mailbox: MailboxId::new(7),
        source: receiver,
    }]);
    assert!(wake.conflicts(&receive));
    assert!(
        receive.conflicts(&wake),
        "the pair conflicts from either side",
    );

    let other = StepFootprint::from_effects(&[Effect::MailboxReceiveAttempt {
        mailbox: MailboxId::new(7),
        source: UnitId::new(2),
    }]);
    assert!(
        !wake.conflicts(&other),
        "the wake reaches only the unit it names",
    );
}

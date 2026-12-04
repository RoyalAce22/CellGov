//! Determinism-replay and trace-invariant assertions exercised across the stock scenario fixtures.

use super::*;
use crate::fixtures::{
    dma_block_unblock_scenario, fake_isa_scenario, mailbox_roundtrip_scenario,
    round_robin_fairness_scenario, ScenarioFixture,
};
use crate::runner::ScenarioOutcome;
use crate::world::{CountingUnit, WritingUnit};
use cellgov_core::Runtime;
use cellgov_time::Budget;

#[test]
fn empty_fixture_replays_identically() {
    let result = assert_deterministic_replay(ScenarioFixture::empty, 5);
    assert_eq!(result.outcome, ScenarioOutcome::Stalled);
    assert_eq!(result.steps_taken, 0);
}

#[test]
fn counting_unit_scenario_replays_identically() {
    let result = assert_deterministic_replay(
        || {
            ScenarioFixture::builder()
                .memory_size(16)
                .budget(Budget::new(1))
                .max_steps(100)
                .register(|rt: &mut Runtime| {
                    rt.register_unit_with(|id| CountingUnit::new(id, 5));
                    rt.register_unit_with(|id| CountingUnit::new(id, 7));
                })
                .build()
        },
        3,
    );
    assert_eq!(result.outcome, ScenarioOutcome::Stalled);
    assert_eq!(result.steps_taken, 12);
}

#[test]
fn writing_unit_scenario_replays_identically() {
    let result = assert_deterministic_replay(
        || {
            ScenarioFixture::builder()
                .memory_size(16)
                .budget(Budget::new(1))
                .max_steps(100)
                .register(|rt: &mut Runtime| {
                    rt.register_unit_with(|id| WritingUnit::at_zero(id, 4));
                })
                .build()
        },
        4,
    );
    assert_eq!(result.outcome, ScenarioOutcome::Stalled);
    assert_eq!(result.steps_taken, 4);
}

#[test]
#[should_panic(expected = "requires at least 2 runs")]
fn replay_with_one_run_panics() {
    assert_deterministic_replay(ScenarioFixture::empty, 1);
}

/// Runs `check` and adds the row `name` to the text of a panic it raises.
fn in_row(name: &str, check: impl FnOnce()) {
    if let Err(payload) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)) {
        let detail = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("a panic with no text");
        panic!("{name}: {detail}");
    }
}

type Build = fn() -> ScenarioFixture;
type TraceCheck = fn(&[u8]);

/// The stock scenarios that the trace invariants check.
const INVARIANT_SCENARIOS: &[(&str, Build)] = &[
    ("round_robin_fairness(3, 5)", || {
        round_robin_fairness_scenario(3, 5)
    }),
    ("mailbox_roundtrip(0x42)", || {
        mailbox_roundtrip_scenario(0x42)
    }),
    ("dma_block_unblock", dma_block_unblock_scenario),
    ("fake_isa", fake_isa_scenario),
];

/// The trace invariants, each named for the failure text.
const INVARIANTS: &[(&str, TraceCheck)] = &[
    ("guest time monotonic", assert_guest_time_monotonic),
    (
        "epoch strictly increasing",
        assert_epoch_strictly_increasing,
    ),
    (
        "finished units not rescheduled",
        assert_finished_units_not_rescheduled,
    ),
];

#[test]
fn every_fixture_satisfies_every_invariant() {
    assert_eq!(INVARIANT_SCENARIOS.len(), 4);
    assert_eq!(INVARIANTS.len(), 3);
    for (scenario, build) in INVARIANT_SCENARIOS {
        let result = run(build());
        for (invariant, check) in INVARIANTS {
            in_row(&format!("{scenario}, {invariant}"), || {
                check(&result.trace_bytes)
            });
        }
    }
}

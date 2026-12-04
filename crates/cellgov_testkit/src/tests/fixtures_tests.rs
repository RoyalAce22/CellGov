//! Scenario fixture builders -- schedule shape, final-state hashes, and panic guards on degenerate inputs.

use super::*;
use crate::assertions::assert_deterministic_replay;
use crate::runner::{run, ScenarioOutcome};
use cellgov_event::UnitId;
use cellgov_trace::{TraceReader, TraceRecord, TracedEffectKind};
use std::collections::BTreeMap;

/// `li r11, 22` is `addi r11, r0, 22`: opcode 14, rD 11, rA 0.
#[test]
fn the_exit_stub_loads_sys_process_exit_into_r11_then_traps() {
    assert_eq!(
        process_exit_stub(),
        [0x39, 0x60, 0x00, 0x16, 0x44, 0x00, 0x00, 0x02]
    );
}

fn unloadable_lv2_scenario() -> ScenarioFixture {
    let spu: cellgov_core::SpuFactory = Box::new(|_, _| {
        Err(cellgov_core::SpuFactoryError::ImageLoad {
            detail: "unused".to_string(),
        })
    });
    lv2_driven_scenario(b"not an elf".to_vec(), Vec::new(), Budget::new(1), 1, spu)
}

/// The builder cannot refuse from inside its seed callback, so a debug
/// build names the loader's refusal there.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "the microtest PPU ELF failed to load")]
fn an_lv2_driven_scenario_whose_ppu_image_does_not_load_names_the_cause() {
    let _ = unloadable_lv2_scenario().build_runtime();
}

/// A release build leaves the registry empty for the caller to check.
#[cfg(not(debug_assertions))]
#[test]
fn an_lv2_driven_scenario_whose_ppu_image_does_not_load_registers_no_unit() {
    assert!(unloadable_lv2_scenario()
        .build_runtime()
        .registry()
        .is_empty());
}

#[test]
fn empty_fixture_has_zero_defaults() {
    let f = ScenarioFixture::empty();
    assert_eq!(f.memory_size, 0);
    assert_eq!(f.budget, Budget::new(0));
    assert_eq!(f.max_steps, 1);
}

#[test]
fn builder_overrides_each_field() {
    let f = ScenarioFixture::builder()
        .memory_size(128)
        .budget(Budget::new(7))
        .max_steps(42)
        .build();
    assert_eq!(f.memory_size, 128);
    assert_eq!(f.budget, Budget::new(7));
    assert_eq!(f.max_steps, 42);
}

/// Units in `UnitScheduled` order.
fn scheduled_unit_sequence(trace_bytes: &[u8]) -> Vec<UnitId> {
    TraceReader::new(trace_bytes)
        .map(|r| r.expect("decode"))
        .filter_map(|r| match r {
            TraceRecord::UnitScheduled { unit, .. } => Some(unit),
            _ => None,
        })
        .collect()
}

#[test]
fn round_robin_fairness_visits_units_in_strict_id_order() {
    let result = run(round_robin_fairness_scenario(3, 4));
    assert_eq!(result.outcome, ScenarioOutcome::Stalled);
    assert_eq!(result.steps_taken, 12);

    let sequence = scheduled_unit_sequence(&result.trace_bytes);
    assert_eq!(sequence.len(), 12);
    let expected: Vec<UnitId> = (0..12).map(|i| UnitId::new((i % 3) as u64)).collect();
    assert_eq!(sequence, expected);
}

#[test]
fn round_robin_fairness_no_unit_starves() {
    let result = run(round_robin_fairness_scenario(4, 5));
    assert_eq!(result.steps_taken, 20);
    let sequence = scheduled_unit_sequence(&result.trace_bytes);
    let mut counts: BTreeMap<UnitId, usize> = BTreeMap::new();
    for u in sequence {
        *counts.entry(u).or_insert(0) += 1;
    }
    assert_eq!(counts.len(), 4);
    for (id, count) in counts {
        assert_eq!(count, 5, "unit {} got {count} steps, expected 5", id.raw());
    }
}

#[test]
fn round_robin_fairness_replays_identically() {
    assert_deterministic_replay(|| round_robin_fairness_scenario(3, 7), 4);
}

#[test]
fn round_robin_fairness_single_unit_degenerate_case() {
    let result = run(round_robin_fairness_scenario(1, 5));
    assert_eq!(result.outcome, ScenarioOutcome::Stalled);
    assert_eq!(result.steps_taken, 5);
    let sequence = scheduled_unit_sequence(&result.trace_bytes);
    assert!(sequence.iter().all(|u| *u == UnitId::new(0)));
}

#[test]
#[should_panic(expected = "needs at least 1 unit")]
fn round_robin_fairness_zero_units_panics() {
    let _ = round_robin_fairness_scenario(0, 5);
}

#[test]
#[should_panic(expected = "needs at least 1 step")]
fn round_robin_fairness_zero_steps_panics() {
    let _ = round_robin_fairness_scenario(3, 0);
}

/// Units in `EffectEmitted` order.
fn emitted_effect_units(trace_bytes: &[u8]) -> Vec<UnitId> {
    TraceReader::new(trace_bytes)
        .map(|r| r.expect("decode"))
        .filter_map(|r| match r {
            TraceRecord::EffectEmitted { unit, .. } => Some(unit),
            _ => None,
        })
        .collect()
}

/// Effect kinds in `EffectEmitted` order.
fn effect_kinds(trace_bytes: &[u8]) -> Vec<TracedEffectKind> {
    TraceReader::new(trace_bytes)
        .map(|r| r.expect("decode"))
        .filter_map(|r| match r {
            TraceRecord::EffectEmitted { kind, .. } => Some(kind),
            _ => None,
        })
        .collect()
}

/// Runs `check` and adds the row `name` to the text of a panic it raises.
fn in_row<T>(name: &str, check: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)).unwrap_or_else(|payload| {
        let detail = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("a panic with no text");
        panic!("{name}: {detail}")
    })
}

/// A stock scenario, the steps it takes before it stalls, and the runs its replay compares.
struct RunCase {
    name: &'static str,
    build: fn() -> ScenarioFixture,
    steps: usize,
    replay_runs: usize,
}

const RUN_CASES: &[RunCase] = &[
    RunCase {
        name: "write_conflict(3)",
        build: || write_conflict_scenario(3),
        steps: 6,
        replay_runs: 3,
    },
    RunCase {
        name: "mailbox_send(5)",
        build: || mailbox_send_scenario(5),
        steps: 5,
        replay_runs: 3,
    },
    RunCase {
        name: "signal_update(5)",
        build: || signal_update_scenario(5),
        steps: 5,
        replay_runs: 3,
    },
    RunCase {
        name: "mailbox_roundtrip(0x42)",
        build: || mailbox_roundtrip_scenario(0x42),
        steps: 5,
        replay_runs: 4,
    },
    // Submitter: 1 step (submit+block). Burner: 32 steps to move its
    // clock from 1 to 33 (completion fires at 33). Submitter: 1 step
    // (wake+finish). Burner: 8 remaining steps. Total: 42.
    RunCase {
        name: "dma_block_unblock",
        build: dma_block_unblock_scenario,
        steps: 42,
        replay_runs: 3,
    },
    // LoadImm + SharedStore + MailboxSend + End = 4 steps.
    RunCase {
        name: "fake_isa",
        build: fake_isa_scenario,
        steps: 4,
        replay_runs: 3,
    },
    RunCase {
        name: "store_order(2)",
        build: || store_order_scenario(2),
        steps: 4,
        replay_runs: 3,
    },
    // The lowest-clock order writes the gate first, so the poller
    // finishes on its first read.
    RunCase {
        name: "schedule_dependent_length(8)",
        build: || schedule_dependent_length_scenario(8),
        steps: 2,
        replay_runs: 3,
    },
];

#[test]
fn every_fixture_stalls_at_its_step_count_and_replays() {
    assert_eq!(RUN_CASES.len(), 8);
    for case in RUN_CASES {
        let result = in_row(case.name, || {
            assert_deterministic_replay(case.build, case.replay_runs)
        });
        assert_eq!(
            result.outcome,
            ScenarioOutcome::Stalled,
            "{}: outcome",
            case.name
        );
        assert_eq!(result.steps_taken, case.steps, "{}: steps taken", case.name);
    }
}

/// A stock scenario and the effect kinds its trace emits.
///
/// `kept` names the kinds compared; `None` compares every kind.
struct EffectCase {
    name: &'static str,
    build: fn() -> ScenarioFixture,
    kept: Option<&'static [TracedEffectKind]>,
    expected: &'static [TracedEffectKind],
}

const EFFECT_CASES: &[EffectCase] = &[
    EffectCase {
        name: "mailbox_send(6) sends once per message",
        build: || mailbox_send_scenario(6),
        kept: Some(&[TracedEffectKind::MailboxSend]),
        expected: &[TracedEffectKind::MailboxSend; 6],
    },
    EffectCase {
        name: "signal_update(7) signals once per step",
        build: || signal_update_scenario(7),
        kept: Some(&[TracedEffectKind::SignalUpdate]),
        expected: &[TracedEffectKind::SignalUpdate; 7],
    },
    // Step 1 (sender): MailboxSend, WakeUnit, WaitOnEvent
    // Step 2 (responder): MailboxReceiveAttempt
    // Step 3 (responder): MailboxSend, WakeUnit
    // Step 4 (sender): MailboxReceiveAttempt
    // Step 5 (sender): TraceMarker
    EffectCase {
        name: "mailbox_roundtrip(0x42) runs the full exchange",
        build: || mailbox_roundtrip_scenario(0x42),
        kept: None,
        expected: &[
            TracedEffectKind::MailboxSend,
            TracedEffectKind::WakeUnit,
            TracedEffectKind::WaitOnEvent,
            TracedEffectKind::MailboxReceiveAttempt,
            TracedEffectKind::MailboxSend,
            TracedEffectKind::WakeUnit,
            TracedEffectKind::MailboxReceiveAttempt,
            TracedEffectKind::TraceMarker,
        ],
    },
    // `EffectEmitted` carries the kind and not the payload. The sender
    // emits its final marker only after it receives the response.
    EffectCase {
        name: "mailbox_roundtrip(0x100) ends on one marker",
        build: || mailbox_roundtrip_scenario(0x100),
        kept: Some(&[TracedEffectKind::TraceMarker]),
        expected: &[TracedEffectKind::TraceMarker],
    },
    EffectCase {
        name: "dma_block_unblock enqueues then waits",
        build: dma_block_unblock_scenario,
        kept: Some(&[TracedEffectKind::DmaEnqueue, TracedEffectKind::WaitOnEvent]),
        expected: &[TracedEffectKind::DmaEnqueue, TracedEffectKind::WaitOnEvent],
    },
    EffectCase {
        name: "fake_isa stores then sends",
        build: fake_isa_scenario,
        kept: None,
        expected: &[
            TracedEffectKind::SharedWriteIntent,
            TracedEffectKind::MailboxSend,
        ],
    },
];

#[test]
fn every_fixture_emits_its_effect_sequence() {
    assert_eq!(EFFECT_CASES.len(), 6);
    for case in EFFECT_CASES {
        let result = run((case.build)());
        let emitted: Vec<TracedEffectKind> = effect_kinds(&result.trace_bytes)
            .into_iter()
            .filter(|kind| case.kept.is_none_or(|kept| kept.contains(kind)))
            .collect();
        assert_eq!(emitted, case.expected, "{}: effect kinds", case.name);
    }
}

#[test]
fn write_conflict_writes_alternate_between_units_in_id_order() {
    let result = run(write_conflict_scenario(4));
    let effect_units = emitted_effect_units(&result.trace_bytes);
    assert_eq!(effect_units.len(), 8);
    let expected: Vec<UnitId> = (0..8).map(|i| UnitId::new((i % 2) as u64)).collect();
    assert_eq!(effect_units, expected);
}

#[test]
fn write_conflict_last_writer_wins_via_hash_equivalence() {
    use cellgov_mem::GuestMemory;
    use cellgov_trace::StateHash;

    // Under the lowest-clock order with matching step costs and counts,
    // unit 1's last commit wins: [steps_per_unit; 4] at addr 0.
    let steps = 5u64;
    let result = run(write_conflict_scenario(steps));

    let mut expected = GuestMemory::new(16);
    expected
        .apply_commit(
            ByteRange::new(GuestAddr::new(0), 4).unwrap(),
            &[steps as u8; 4],
        )
        .unwrap();
    let expected_hash = StateHash::new(expected.content_hash());

    assert_eq!(result.final_memory_hash, expected_hash);
}

#[test]
#[should_panic(expected = "needs at least 1 step")]
fn write_conflict_zero_steps_panics() {
    let _ = write_conflict_scenario(0);
}

#[test]
fn mailbox_send_scenario_final_sync_hash_matches_expected_registry() {
    // Parallel runtime mirrors every sync source the hash aggregates.
    use cellgov_core::Runtime;
    use cellgov_mem::GuestMemory;
    use cellgov_trace::StateHash;
    let result = run(mailbox_send_scenario(5));

    let mut expected = Runtime::new(GuestMemory::new(16), Budget::new(1), 100);
    let mb = expected.mailbox_registry_mut().register(4);
    for n in 1..=5u32 {
        expected
            .mailbox_registry_mut()
            .get_mut(mb)
            .unwrap()
            .force_send(n);
    }
    assert_eq!(
        result.final_sync_hash,
        StateHash::new(expected.sync_state_hash())
    );
}

#[test]
#[should_panic(expected = "needs at least 1 message")]
fn mailbox_send_scenario_zero_messages_panics() {
    let _ = mailbox_send_scenario(0);
}

#[test]
fn signal_update_scenario_final_sync_hash_matches_expected_register() {
    // After `bit_count` distinct-bit OR-merges the register is
    // (1 << bit_count) - 1.
    use cellgov_core::Runtime;
    use cellgov_mem::GuestMemory;
    use cellgov_trace::StateHash;
    let bit_count = 6u64;
    let result = run(signal_update_scenario(bit_count));

    let mut expected = Runtime::new(GuestMemory::new(16), Budget::new(1), 100);
    let sig = expected.signal_registry_mut().register();
    let final_value = (1u32 << bit_count as u32) - 1;
    expected
        .signal_registry_mut()
        .get_mut(sig)
        .unwrap()
        .or_in(final_value);
    assert_eq!(
        result.final_sync_hash,
        StateHash::new(expected.sync_state_hash())
    );
}

#[test]
#[should_panic(expected = "needs at least 1 bit")]
fn signal_update_scenario_zero_bits_panics() {
    let _ = signal_update_scenario(0);
}

#[test]
#[should_panic(expected = "must be <= 32")]
fn signal_update_scenario_more_than_32_bits_panics() {
    let _ = signal_update_scenario(33);
}

#[test]
fn dma_block_unblock_transfer_lands_in_committed_memory() {
    use cellgov_mem::GuestMemory;
    use cellgov_trace::StateHash;
    let result = run(dma_block_unblock_scenario());
    let mut expected_mem = GuestMemory::new(256);
    expected_mem
        .apply_commit(
            ByteRange::new(GuestAddr::new(0), 4).unwrap(),
            &[0xde, 0xad, 0xbe, 0xef],
        )
        .unwrap();
    expected_mem
        .apply_commit(
            ByteRange::new(GuestAddr::new(128), 4).unwrap(),
            &[0xde, 0xad, 0xbe, 0xef],
        )
        .unwrap();
    assert_eq!(
        result.final_memory_hash,
        StateHash::new(expected_mem.content_hash())
    );
}

#[test]
fn mailbox_roundtrip_final_mailboxes_are_empty() {
    use cellgov_core::Runtime;
    use cellgov_mem::GuestMemory;
    use cellgov_trace::StateHash;
    let result = run(mailbox_roundtrip_scenario(0x42));
    let mut expected = Runtime::new(GuestMemory::new(16), Budget::new(1), 100);
    expected.mailbox_registry_mut().register(4); // cmd
    expected.mailbox_registry_mut().register(4); // resp
    assert_eq!(
        result.final_sync_hash,
        StateHash::new(expected.sync_state_hash())
    );
}

#[test]
fn fake_isa_scenario_committed_memory_matches_expected() {
    use cellgov_mem::GuestMemory;
    use cellgov_trace::StateHash;
    let result = run(fake_isa_scenario());
    let mut expected_mem = GuestMemory::new(256);
    expected_mem
        .apply_commit(
            ByteRange::new(GuestAddr::new(0), 4).unwrap(),
            &[0xab, 0xab, 0xab, 0xab],
        )
        .unwrap();
    assert_eq!(
        result.final_memory_hash,
        StateHash::new(expected_mem.content_hash())
    );
}

#[test]
fn fake_isa_scenario_mailbox_has_message() {
    use cellgov_core::Runtime;
    use cellgov_mem::GuestMemory;
    use cellgov_trace::StateHash;
    let result = run(fake_isa_scenario());
    let mut expected = Runtime::new(GuestMemory::new(256), Budget::new(1), 100);
    let mb = expected.mailbox_registry_mut().register(4);
    expected
        .mailbox_registry_mut()
        .get_mut(mb)
        .unwrap()
        .force_send(0xab);
    assert_eq!(
        result.final_sync_hash,
        StateHash::new(expected.sync_state_hash())
    );
}

/// The lowest-clock order ends on unit 1's byte. The byte names the
/// writing unit, so another order ends on the other unit's byte.
#[test]
fn store_order_ends_on_the_last_writer_s_own_value() {
    use cellgov_mem::GuestMemory;
    use cellgov_trace::StateHash;

    let result = run(store_order_scenario(3));
    let mut expected = GuestMemory::new(16);
    expected
        .apply_commit(ByteRange::new(GuestAddr::new(0), 4).unwrap(), &[0xB2; 4])
        .unwrap();
    assert_eq!(
        result.final_memory_hash,
        StateHash::new(expected.content_hash())
    );
}

#[test]
#[should_panic(expected = "needs at least 1 step")]
fn store_order_zero_steps_panics() {
    let _ = store_order_scenario(0);
}

#[test]
#[should_panic(expected = "room to outrun")]
fn schedule_dependent_length_refuses_a_limit_with_no_room() {
    let _ = schedule_dependent_length_scenario(1);
}

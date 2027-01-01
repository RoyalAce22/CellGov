//! Named synthetic scenario execution, trace decode, and report determinism.

use super::*;
use cellgov_compare::observe_with_determinism_check;
use cellgov_explore::ExplorationConfig;
use cellgov_trace::TraceReader;

#[test]
fn every_named_scenario_runs_successfully() {
    for name in SCENARIOS {
        let (label, result) =
            run_scenario(name).unwrap_or_else(|| panic!("scenario {name} not found"));
        assert_eq!(
            result.outcome,
            ScenarioOutcome::Stalled,
            "scenario {label} did not stall cleanly"
        );
        assert!(result.steps_taken > 0, "scenario {label} took zero steps");
    }
}

#[test]
fn unknown_scenario_returns_none() {
    assert!(run_scenario("nonexistent").is_none());
}

#[test]
fn report_is_deterministic_across_runs() {
    let (l1, r1) = run_scenario("fairness").unwrap();
    let (l2, r2) = run_scenario("fairness").unwrap();
    assert_eq!(report(l1, &r1), report(l2, &r2));
}

#[test]
fn dump_does_not_panic_for_any_scenario() {
    for name in SCENARIOS {
        let (_, result) = run_scenario(name).unwrap_or_else(|| panic!("scenario {name} not found"));
        let records: Vec<_> = TraceReader::new(&result.trace_bytes)
            .enumerate()
            .map(|(i, r)| {
                r.unwrap_or_else(|e| {
                    panic!("scenario {name} decode failed at record index {i}: {e:?}")
                })
            })
            .collect();
        assert!(
            !records.is_empty(),
            "scenario {name} produced no trace records"
        );
    }
}

#[test]
fn report_includes_sync_hash_field() {
    let (label, result) = run_scenario("isa").unwrap();
    let r = report(label, &result);
    assert!(r.contains("sync_hash: 0x"));
}

#[test]
fn report_names_the_command_or_the_call_that_stopped_the_run() {
    let command = cellgov_core::RefusedGpuCommand {
        slot: 1,
        get: 0x1000,
        stop: cellgov_core::GpuCommandStop::NoEnd,
    };
    let call = cellgov_lv1::HypercallRefusal::Unmodelled {
        number: 74,
        unit: cellgov_event::UnitId::new(0),
        pc: 0x40,
    };
    let cases = [
        (
            ScenarioOutcome::GpuCommandRefused(command),
            "outcome: GpuCommandRefused (GPU context 1 at offset 0x1000: ",
        ),
        (
            ScenarioOutcome::HypercallRefused(call),
            "outcome: HypercallRefused (get_logical_partition_id (74) from UnitId(0) at pc \
             0x0000000000000040)",
        ),
    ];
    for (outcome, start) in cases {
        let (label, mut result) = run_scenario("isa").unwrap();
        result.outcome = outcome;
        let report = report(label, &result);
        let outcome = report.lines().nth(1).unwrap();
        assert!(outcome.starts_with(start), "{outcome}");
    }
}

#[test]
fn compare_succeeds_for_every_scenario() {
    for name in SCENARIOS {
        let factory = scenario_factory(name).unwrap_or_else(|| panic!("scenario {name} not found"));
        let result = observe_with_determinism_check(&factory, &[]);
        assert!(
            result.is_ok(),
            "compare failed for {name}: {:?}",
            result.err()
        );
    }
}

#[test]
fn scenario_factory_accepts_full_names() {
    assert!(scenario_factory("mailbox_send").is_some());
    assert!(scenario_factory("dma_block_unblock").is_some());
    assert!(scenario_factory("fake_isa").is_some());
    assert!(scenario_factory("round_robin_fairness").is_some());
    assert!(scenario_factory("write_conflict").is_some());
    assert!(scenario_factory("signal_update").is_some());
    assert!(scenario_factory("mailbox_roundtrip").is_some());
}

#[test]
fn scenario_factory_returns_none_for_unknown() {
    assert!(scenario_factory("nonexistent").is_none());
}

#[test]
fn explore_runs_for_multi_unit_scenarios() {
    for name in &["fairness", "conflict", "mailbox"] {
        let factory = scenario_factory(name).unwrap_or_else(|| panic!("scenario {name} not found"));
        let config = ExplorationConfig::default();
        let result = cellgov_explore::explore(|| factory().build_runtime(), &config);
        assert!(
            result.is_some(),
            "scenario {name} should have branching points"
        );
    }
}

#[test]
fn explore_single_unit_returns_none() {
    let factory = scenario_factory("isa").expect("isa scenario exists");
    let config = ExplorationConfig::default();
    let result = cellgov_explore::explore(|| factory().build_runtime(), &config);
    assert!(result.is_none(), "single-unit isa has no branching points");
}

/// The ELF microtests whose whole schedule space fits the default
/// exploration bound. `barrier_wakeup`'s two SPUs fill all 256
/// alternate schedules and leave the search inconclusive.
///
/// Each name comes with its count of alternate schedules:
///
/// - `mailbox_roundtrip`: the SPU's first step reads the mailbox that the
///   PPU writes. The search runs that pair in both orders. When the SPU
///   reads first, the search also moves the PPU's group join.
/// - `atomic_reservation`: the PPU's group join shares nothing with the
///   SPU's first step, which holds the atomic pair. The search moves the
///   join only past the SPU's wait for its first transfer.
#[cfg(feature = "microtests")]
const WHOLLY_EXPLORED: &[(&str, usize)] = &[("mailbox_roundtrip", 2), ("atomic_reservation", 1)];

#[cfg(feature = "microtests")]
#[test]
fn explore_micro_runs_for_elf_microtests() {
    // The `microtests` feature requires the ELF fixtures under `tests/micro/`.
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let repo_root = std::path::Path::new(&manifest_dir)
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let config = ExplorationConfig::default();
    for &(name, alternates) in WHOLLY_EXPLORED {
        assert!(
            MICROTESTS.contains(&name),
            "{name} is not an explore micro target"
        );
        let base = crate::cli::scenarios::microtest_build_dir(repo_root, name)
            .unwrap_or_else(|e| panic!("{e}"));
        let ppu_path = base.join(format!("{name}.elf"));
        let spu_path = base.join("spu_main.elf");
        assert!(
            ppu_path.is_file() && spu_path.is_file(),
            "microtest {name} not built: expected {} and {}. Build it \
             with its build.sh.",
            ppu_path.display(),
            spu_path.display(),
        );
        // The working directory is process-global. Pass the input root so parallel tests keep their own path resolution.
        let result = cellgov_explore::explore(
            || {
                build_lv2_fixture_under(repo_root, name)
                    .expect("microtest fixture loads")
                    .build_runtime()
            },
            &config,
        );
        assert!(
            result.is_some(),
            "microtest {name} should have branching points"
        );
        let r = result.unwrap();
        assert_eq!(
            r.baseline_stop,
            cellgov_explore::StopReason::Stalled,
            "microtest {name}'s baseline runs to its end"
        );
        assert!(!r.bounds_hit, "microtest {name} fits the default bound");
        assert_eq!(
            r.schedules.len(),
            alternates,
            "microtest {name}'s alternate schedules"
        );
        assert_eq!(
            r.outcome,
            cellgov_explore::OutcomeClass::ScheduleStable,
            "microtest {name} should be schedule-stable"
        );
    }
}

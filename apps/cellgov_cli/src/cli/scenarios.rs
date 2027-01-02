//! Scenario registry: named testkit scenarios, LV2 microtest
//! fixtures, and the deterministic `report` formatter used by the
//! bare-scenario dispatch path.

use cellgov_testkit::fixtures::{self, ScenarioFixture};
use cellgov_testkit::runner::{run, ScenarioOutcome, ScenarioResult};

use super::exit::CommandError;
use super::run_warnings::{report_first_invariant_break, report_first_mfc_exception};
use super::self_load::load_file;

pub(crate) fn run_scenario(name: &str) -> Option<(&str, ScenarioResult)> {
    let (label, fixture) = match name {
        "fairness" => (
            "round-robin-fairness(3 units, 5 steps each)",
            fixtures::round_robin_fairness_scenario(3, 5),
        ),
        "conflict" => (
            "write-conflict(3 steps each)",
            fixtures::write_conflict_scenario(3),
        ),
        "mailbox" => (
            "mailbox-roundtrip(command=0x42)",
            fixtures::mailbox_roundtrip_scenario(0x42),
        ),
        "dma" => ("dma-block-unblock", fixtures::dma_block_unblock_scenario()),
        "send" => (
            "mailbox-send(5 messages)",
            fixtures::mailbox_send_scenario(5),
        ),
        "signal" => ("signal-update(4 bits)", fixtures::signal_update_scenario(4)),
        "isa" => ("fake-isa-integration", fixtures::fake_isa_scenario()),
        _ => return None,
    };
    let result = run(fixture);
    report_first_invariant_break(result.first_invariant_break.as_ref());
    let exception = result.mfc_exception.map(|e| e.to_string());
    report_first_mfc_exception(exception.as_deref());
    Some((label, result))
}

/// Supplies a fixture factory for comparison runs.
/// Each call to the factory creates a fresh fixture.
pub(crate) fn scenario_factory(name: &str) -> Option<Box<dyn Fn() -> ScenarioFixture>> {
    let factory: Box<dyn Fn() -> ScenarioFixture> = match name {
        "fairness" | "round_robin_fairness" => {
            Box::new(|| fixtures::round_robin_fairness_scenario(3, 5))
        }
        "conflict" | "write_conflict" => Box::new(|| fixtures::write_conflict_scenario(3)),
        "mailbox" | "mailbox_roundtrip" => Box::new(|| fixtures::mailbox_roundtrip_scenario(0x42)),
        "dma" | "dma_block_unblock" => Box::new(fixtures::dma_block_unblock_scenario),
        "send" | "mailbox_send" => Box::new(|| fixtures::mailbox_send_scenario(5)),
        "signal" | "signal_update" => Box::new(|| fixtures::signal_update_scenario(4)),
        "isa" | "fake_isa" => Box::new(fixtures::fake_isa_scenario),
        _ => return None,
    };
    Some(factory)
}

pub(crate) const SCENARIOS: &[&str] = &[
    "fairness", "conflict", "mailbox", "dma", "send", "signal", "isa",
];

pub(crate) const MICROTESTS: &[&str] =
    &["barrier_wakeup", "mailbox_roundtrip", "atomic_reservation"];

/// Builds a fixture from the named LV2 microtest's PPU and SPU ELF files.
///
/// # Errors
///
/// Returns an error in either case:
///
/// - The suite cannot identify the named microtest.
/// - Either ELF cannot be read.
pub(crate) fn build_lv2_fixture(name: &str) -> Result<ScenarioFixture, CommandError> {
    build_lv2_fixture_under(std::path::Path::new("."), name)
}

/// Builds and validates an LV2-driven ELF microtest runtime.
///
/// # Errors
///
/// Returns an error if the fixture cannot be built or if runtime
/// construction produced no execution units.
pub(crate) fn build_lv2_runtime(name: &str) -> Result<cellgov_core::Runtime, CommandError> {
    let rt = build_lv2_fixture(name)?.build_runtime();
    if rt.registry().is_empty() {
        return Err(CommandError::failed(format!(
            "microtest {name}: runtime construction produced no execution units"
        )));
    }
    Ok(rt)
}

/// Builds a microtest fixture under an explicit input root.
///
/// The explicit root avoids changes to the process-wide working directory.
///
/// # Errors
///
/// See [`build_lv2_fixture`].
pub(crate) fn build_lv2_fixture_under(
    root: &std::path::Path,
    name: &str,
) -> Result<ScenarioFixture, CommandError> {
    let base = microtest_build_dir(root, name)?;
    let ppu_elf = load_file(&base.join(format!("{name}.elf")).to_string_lossy())?;
    let spu_elf = load_file(&base.join("spu_main.elf").to_string_lossy())?;
    Ok(fixtures::lv2_driven_scenario(
        ppu_elf,
        spu_elf,
        cellgov_time::Budget::new(100_000),
        10_000,
        Box::new(cellgov_boot::prepare::spu_unit),
    ))
}

/// The build output directory of microtest `name` in the suite under
/// `root`.
///
/// # Errors
///
/// Returns an error when the suite cannot be read or holds no such test.
pub(crate) fn microtest_build_dir(
    root: &std::path::Path,
    name: &str,
) -> Result<std::path::PathBuf, CommandError> {
    cellgov_compare::micro_suite::MicroSuite::at(root)
        .build_dir(name)
        .map_err(|error| CommandError::failed(format!("microtest {name}: {error}")))
}

type MicrotestRegion = (&'static str, u64, u64);
type MicrotestRegionDefinition = (&'static str, Vec<MicrotestRegion>);

/// Returns the symbol and region specifications for a microtest.
///
/// # Errors
///
/// Returns an error if `name` is not registered.
pub(crate) fn microtest_region_defs(name: &str) -> Result<MicrotestRegionDefinition, CommandError> {
    Ok(match name {
        "barrier_wakeup" => ("buf", vec![("spu0_result", 0, 8), ("spu1_result", 16, 8)]),
        "mailbox_roundtrip" => ("result", vec![("result", 0, 8)]),
        "atomic_reservation" => ("buf", vec![("header", 0, 8), ("data", 16, 128)]),
        _ => {
            return Err(CommandError::failed(format!(
                "no region defs for microtest: {name}"
            )))
        }
    })
}

/// Format a [`ScenarioResult`] as a deterministic, ASCII-only summary.
pub(crate) fn report(name: &str, result: &ScenarioResult) -> String {
    let outcome = match result.outcome {
        ScenarioOutcome::Stalled => "Stalled".to_owned(),
        ScenarioOutcome::Faulted => "Faulted".to_owned(),
        ScenarioOutcome::MaxStepsExceeded => "MaxStepsExceeded".to_owned(),
        ScenarioOutcome::TimeOverflow => "TimeOverflow".to_owned(),
        ScenarioOutcome::CommitRefused(e) => format!("CommitRefused ({e})"),
        ScenarioOutcome::HypercallRefused(refusal) => {
            format!(
                "HypercallRefused ({})",
                cellgov_boot::refusal_text(&refusal)
            )
        }
        ScenarioOutcome::HostWriteUnsettled(e) => format!("HostWriteUnsettled ({e})"),
        ScenarioOutcome::GpuCommandRefused(e) => format!("GpuCommandRefused ({e})"),
    };
    format!(
        "scenario: {name}\noutcome: {outcome}\nsteps_taken: {steps}\ntrace_bytes: {bytes}\nmemory_hash: 0x{mem:016x}\nstatus_hash: 0x{status:016x}\nsync_hash: 0x{sync:016x}",
        steps = result.steps_taken,
        bytes = result.trace_bytes.len(),
        mem = result.final_memory_hash.raw(),
        status = result.final_unit_status_hash.raw(),
        sync = result.final_sync_hash.raw(),
    )
}

#[cfg(test)]
#[path = "tests/scenarios_tests.rs"]
mod tests;

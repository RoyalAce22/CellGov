use std::path::{Path, PathBuf};

use super::error::FuzzCliError;
use super::harness::run_inner;
use super::ppu_reference::{campaign_exit_code, render_ppu_reference};

use crate::cli::exit::CommandExitCode;
use crate::cli::exit_codes;
use crate::cli::parse::try_parse;
use crate::commands::dev::fuzz::{FuzzArgs, FuzzCommand};
use crate::commands::dev::DevCommand;
use crate::commands::Command;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/cellgov_fuzz/tests/fixtures/ppu_reference")
}

fn parse(dir: &Path) -> FuzzArgs {
    let argv = [
        "cellgov",
        "dev",
        "fuzz",
        "ppu-reference",
        dir.to_str().expect("utf-8 path"),
    ];
    let cli = try_parse(&argv.iter().map(ToString::to_string).collect::<Vec<_>>())
        .expect("ppu-reference parses");
    let Command::Dev(DevCommand::Fuzz(fuzz)) = cli.command else {
        panic!("fuzz must remain a dev command");
    };
    assert!(matches!(fuzz.command, FuzzCommand::PpuReference(_)));
    fuzz
}

#[test]
fn the_committed_directory_replays_clean() {
    let dir = fixtures();
    let campaign =
        cellgov_fuzz::ppu_reference::run_reference_directory(&dir).expect("the directory reads");
    assert_eq!(campaign_exit_code(&campaign), CommandExitCode::SUCCESS);
    let text = render_ppu_reference(&campaign);
    assert!(
        text.contains(
            "fuzz ppu-reference: addi.json li-r3-7 unit=instruction:addi match differences=[] \
             paths=agree"
        ),
        "{text}"
    );
    assert!(text.contains("missing=0 duplicated=0 unowned=0 stale_pending=0 unknown_pending=0"));
}

#[test]
fn a_differing_file_or_a_gap_fails_and_is_named() {
    let scratch = cellgov_testkit::scratch::scratch_labeled("cli_ppu_reference");
    let dir: &Path = &scratch;
    let fixture = std::fs::read_to_string(fixtures().join("addi.json")).expect("reads");
    let mut wrong: serde_json::Value = serde_json::from_str(&fixture).expect("JSON");
    wrong["vectors"][0]["expected"]["state"]["pc"]["value"] = 8.into();
    std::fs::write(dir.join("addi.json"), wrong.to_string()).expect("writes");
    let failed = run_inner(&parse(dir)).expect("runs");
    assert_eq!(failed, CommandExitCode::new(exit_codes::FAILED));
    let campaign =
        cellgov_fuzz::ppu_reference::run_reference_directory(dir).expect("the directory reads");
    let text = render_ppu_reference(&campaign);
    assert!(
        text.contains("addi.json li-r3-7 unit=instruction:addi differs differences=[StatePc]"),
        "{text}"
    );
    assert!(text.contains("fuzz ppu-reference: missing facility:time_base\n"));
}

/// Writes `addi.json` into `dir` and a pending list that holds every
/// other unit except the `uncovered` ones, so a replay reads one file.
fn addi_with_the_rest_pending(dir: &Path, uncovered: &[&str]) {
    use cellgov_fuzz::ppu_reference::{all_units, unit_key, PPU_REFERENCE_PENDING_FILE};
    std::fs::copy(fixtures().join("addi.json"), dir.join("addi.json")).expect("copies");
    let pending: String = all_units()
        .iter()
        .map(unit_key)
        .filter(|key| key != "instruction:addi" && !uncovered.contains(&key.as_str()))
        .map(|key| key + "\n")
        .collect();
    std::fs::write(dir.join(PPU_REFERENCE_PENDING_FILE), pending).expect("writes");
}

#[test]
fn every_vector_matching_still_fails_when_a_unit_has_no_file_or_pending_entry() {
    let scratch = cellgov_testkit::scratch::scratch_labeled("cli_ppu_reference_gap");
    let dir: &Path = &scratch;
    addi_with_the_rest_pending(dir, &["instruction:vrefp"]);
    assert_eq!(
        run_inner(&parse(dir)).expect("runs"),
        CommandExitCode::new(exit_codes::FAILED)
    );
    let campaign =
        cellgov_fuzz::ppu_reference::run_reference_directory(dir).expect("the directory reads");
    let text = render_ppu_reference(&campaign);
    assert!(text.contains(" 0 failing; "), "{text}");
    assert!(
        text.contains("fuzz ppu-reference: missing instruction:vrefp\n"),
        "{text}"
    );
    assert!(text.contains(" missing=1 "), "{text}");
}

#[test]
fn a_refused_file_fails_counts_as_failing_and_is_unowned() {
    let scratch = cellgov_testkit::scratch::scratch_labeled("cli_ppu_reference_refused");
    let dir: &Path = &scratch;
    addi_with_the_rest_pending(dir, &[]);
    std::fs::write(dir.join("broken.json"), "{").expect("writes");
    assert_eq!(
        run_inner(&parse(dir)).expect("runs"),
        CommandExitCode::new(exit_codes::FAILED)
    );
    let campaign =
        cellgov_fuzz::ppu_reference::run_reference_directory(dir).expect("the directory reads");
    let text = render_ppu_reference(&campaign);
    assert!(
        text.contains("fuzz ppu-reference: broken.json unit=none refused: "),
        "{text}"
    );
    assert!(text.contains(" 1 failing; "), "{text}");
    assert!(text.contains(" missing=0 "), "{text}");
    assert!(
        text.contains("fuzz ppu-reference: unowned broken.json\n"),
        "{text}"
    );
}

#[test]
fn a_file_given_as_the_directory_is_a_failed_operation() {
    let file = fixtures().join("addi.json");
    let error = run_inner(&parse(&file)).expect_err("a file is not a directory");
    assert!(matches!(error, FuzzCliError::PpuReferenceCampaign(_)));
    assert_eq!(error.exit_code(), exit_codes::FAILED);
}

#[test]
fn an_unreadable_directory_is_a_failed_operation() {
    let missing = fixtures().join("no-such-directory");
    let error = run_inner(&parse(&missing)).expect_err("the directory is missing");
    assert!(matches!(error, FuzzCliError::PpuReferenceCampaign(_)));
    assert_eq!(error.exit_code(), exit_codes::FAILED);
}

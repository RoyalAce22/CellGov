//! The reports that `dev ppu-trace-replay`, `dev fuzz raw` and
//! `dev fuzz census` put on the process's stdout. Self-contained: each
//! run reads a trace it writes to scratch, or scans a small interval
//! with no `--output`.

use std::process::{Command, Output};

use cellgov_fuzz::decode_census::DecodeCensusArtifact;
use cellgov_fuzz::raw_decode::{RawDecodeArtifact, RawDecodeStatus};
use cellgov_ppu::differential::rpcs3_capture::{FORMAT_VERSION, HEADER_MAGIC};
use cellgov_testkit::scratch::scratch_labeled;

/// First word of the scanned interval: primary opcode 14 (`addi`).
const START: &str = "0x38000000";

/// Words in the scanned interval.
const WORDS: u64 = 256;

/// `cellgov <args>` with the operator's exported store variables
/// removed, so neither can change the result.
fn cellgov(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cellgov"))
        .args(["--no-color", "--no-progress", "--no-input"])
        .args(args)
        .env_remove("CELLGOV_PS3_VFS_ROOT")
        .env_remove("CELLGOV_NO_FIRMWARE_DIR")
        .output()
        .expect("spawn cellgov")
}

/// The stdout of `out`, which must end in a newline.
fn stdout_line_ended(out: &Output) -> String {
    let stdout = String::from_utf8(out.stdout.clone()).expect("stdout is UTF-8");
    assert!(
        stdout.ends_with('\n'),
        "stdout does not end in a newline:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    stdout
}

#[test]
fn ppu_trace_replay_prints_the_report_of_a_trace_with_no_record() {
    let scratch = scratch_labeled("stdout_reports_ppu_trace_replay");
    let trace = scratch.join("header_only.bin");
    let mut bytes = HEADER_MAGIC.to_le_bytes().to_vec();
    bytes.extend(FORMAT_VERSION.to_le_bytes());
    std::fs::write(&trace, bytes).expect("write the trace");
    let trace = trace.to_str().expect("the scratch path is UTF-8");

    let out = cellgov(&["dev", "ppu-trace-replay", trace, "--format", "json"]);

    assert_eq!(
        out.status.code(),
        Some(10),
        "a trace with no replayed record exits 10; stderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = stdout_line_ended(&out);
    let report: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not the JSON report: {e}\n{stdout}"));
    assert_eq!(report["records"], 0, "{stdout}");
    assert_eq!(report["control_registers"], "none", "{stdout}");
    assert_eq!(report["failure_count"], 0, "{stdout}");
    assert_eq!(report["triage_count"], 0, "{stdout}");
}

#[test]
fn fuzz_raw_without_output_prints_the_artifact() {
    let words = WORDS.to_string();
    let out = cellgov(&[
        "dev",
        "fuzz",
        "raw",
        "ppu",
        "--start",
        START,
        "--count",
        &words,
        "--workers",
        "1",
    ]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "a complete scan with no panic exits 0; stderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = stdout_line_ended(&out);
    let artifact = RawDecodeArtifact::parse_json(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not the raw artifact: {e}\n{stdout}"));
    assert_eq!(
        (
            artifact.domain.first,
            artifact.domain.count,
            artifact.status,
            artifact.processed,
            artifact.panics,
        ),
        (0x3800_0000, WORDS, RawDecodeStatus::Complete, WORDS, 0),
        "{stdout}"
    );
}

#[test]
fn fuzz_census_without_output_prints_the_artifact() {
    let words = WORDS.to_string();
    let out = cellgov(&[
        "dev",
        "fuzz",
        "census",
        "--start",
        START,
        "--count",
        &words,
        "--workers",
        "1",
    ]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "a census with no finding exits 0; stderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = stdout_line_ended(&out);
    let artifact = DecodeCensusArtifact::parse_json(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not the census artifact: {e}\n{stdout}"));
    assert_eq!(
        (
            artifact.domain.first,
            artifact.domain.count,
            artifact.findings()
        ),
        (0x3800_0000, WORDS, 0),
        "{stdout}"
    );
}

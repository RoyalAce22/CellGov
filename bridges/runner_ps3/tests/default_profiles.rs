//! The default profiles file resolves against the workspace root, not
//! the working directory: `runner_ps3 convert` without `--profiles`
//! loads the tracked file when it runs from an empty scratch directory.

use std::process::Command;

/// The microtest whose capture the run converts.
const TEST: &str = "spu_fixed_value";

#[test]
fn the_default_profiles_file_is_found_from_any_working_directory() {
    let Some(frame) = cellgov_micro_suite::reference_capture!(TEST, "cgov_frame.bin") else {
        return;
    };
    let profile = cellgov_micro_suite::micro_suite!()
        .reference_profile()
        .expect("the tracked profiles load");
    let scratch = cellgov_testkit::scratch::scratch();
    let output = Command::new(env!("CARGO_BIN_EXE_runner_ps3"))
        .current_dir(&scratch)
        .args(["convert", "--profile", &profile, "--frame"])
        .arg(frame)
        .arg("--manifest")
        .arg(cellgov_micro_suite::microtest_dir!(TEST).join("manifest.toml"))
        .output()
        .expect("runner_ps3 runs");
    assert!(
        output.status.success(),
        "exit {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.starts_with(b"{"),
        "the observation is the report: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

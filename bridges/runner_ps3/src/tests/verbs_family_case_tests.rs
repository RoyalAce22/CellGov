//! A family case deploys and captures by its ID: `--case` finds it in
//! the workspace suite, the package comes from the case's own build
//! directory, and the capture goes to the case's own directory.

use std::path::{Path, PathBuf};

use cellgov_observation::hardware_capture::{CaptureProvenance, PROVENANCE_FILE};
use cellgov_observation::micro_suite::{MicroSuite, CASES_FILE, FAMILY_TABLE, MICRO_DIR};

use super::*;
use crate::memory_console::{ppu_elf, EXIT_ONLY, PACKAGED_FRAME};

const FAMILY: &str = "fam_probe";

/// The case the tests capture; its sibling `fam_probe_one` is never
/// deployed.
pub(super) const CASE: &str = "fam_probe_two";

/// A family of two cases under the bench's suite, beside one shared build
/// input. Each case's package is built in its own directory, with an
/// EBOOT that names the case. Returns the family's directory.
pub(super) fn family_on_disk(root: &Path) -> PathBuf {
    let common = MicroSuite::at(root).common_dir();
    std::fs::create_dir_all(&common).expect("common dir");
    std::fs::write(common.join("cgov_out.h"), "#pragma once").expect("shared input");
    let dir = root.join(MICRO_DIR).join("ppu").join(FAMILY);
    std::fs::create_dir_all(dir.join("ppu")).expect("family dir");
    std::fs::write(
        dir.join("manifest.toml"),
        format!(
            "[test]\nname = \"{FAMILY}\"\n\n{FAMILY_TABLE}\n\n[observe]\n\
             memory_regions = [{{ name = \"result\", addr = 0, size = 8 }}]\n\n\
             [expect]\noutcome = \"completed\"\n"
        ),
    )
    .expect("manifest");
    std::fs::write(
        dir.join(CASES_FILE),
        "id\tasm\twords\tinputs\trecord\tmay_end_process\n\
         one\tnop\t0x60000000\t-\t-\t1\n\
         two\tnop\t0x60000000\t-\t-\t1\n",
    )
    .expect("cases");
    std::fs::write(dir.join("ppu").join("main.c"), "int main(void);").expect("source");
    for case in ["fam_probe_one", CASE] {
        let build = dir.join("build").join(case);
        let ps3 = build.join("ps3");
        std::fs::create_dir_all(&ps3).expect("build dir");
        std::fs::write(build.join(format!("{case}.elf")), "reference").expect("reference");
        std::fs::write(ps3.join(format!("{case}.elf")), ppu_elf(&EXIT_ONLY)).expect("relink");
        std::fs::write(ps3.join("EBOOT.BIN"), format!("EBOOT of {case}")).expect("eboot");
        std::fs::write(ps3.join("PARAM.SFO"), "PARAM.SFO").expect("sfo");
    }
    dir
}

#[test]
fn a_family_case_captures_by_its_id_into_its_own_directory() {
    let mut bench = Bench::new();
    let family = family_on_disk(&bench.scratch);
    let result = "/dev_hdd0/tmp/cgov_fam_probe_two.bin".to_string();
    bench.console.on_start = Some((result.clone(), PACKAGED_FRAME.to_vec()));
    let mut words = vec!["capture"];
    words.extend(OPERATOR);
    words.extend([
        "--case",
        CASE,
        "--harness-revision",
        "0123456789abcdef",
        "--keep-deployed",
    ]);
    let report = bench.execute(&words).expect("capture");
    let out = family.join(CAPTURE_DIR).join(PROFILE).join(CASE);
    match &report {
        Report::Console {
            capture: Some(capture),
            ..
        } => assert_eq!(capture.out, out),
        other => panic!("{other:?}"),
    }
    let eboot = bench
        .console
        .files
        .iter()
        .find(|(path, _)| path.ends_with("/EBOOT.BIN"))
        .map(|(_, bytes)| bytes.clone())
        .expect("an EBOOT was deployed");
    assert_eq!(eboot, b"EBOOT of fam_probe_two");
    let text = std::fs::read_to_string(out.join(PROVENANCE_FILE)).expect("provenance");
    let record: CaptureProvenance = serde_json::from_str(&text).expect("provenance json");
    assert_eq!(record.microtest.name, CASE);
    assert_eq!(
        record.microtest.sources.keys().collect::<Vec<_>>(),
        ["../../support/common/cgov_out.h", "cases.tsv", "ppu/main.c"]
    );
    assert_eq!(record.frame.result_path, result);
    let suite = MicroSuite::at(&bench.scratch);
    assert_eq!(
        suite.reference_capture_dir(CASE).expect("lookup"),
        Some(out.clone())
    );
    let entry = suite.entry(CASE).expect("entry");
    let profiles = ConsoleProfiles::load(&suite.profiles_path()).expect("profiles");
    capture::replay(&out, &entry, &profiles).expect("the case capture replays");
}

#[test]
fn a_family_manifest_alone_is_refused_with_the_case_flag_named() {
    let mut bench = Bench::new();
    let family = family_on_disk(&bench.scratch);
    let manifest = family.join("manifest.toml").display().to_string();
    let mut words = vec!["deploy"];
    words.extend(OPERATOR);
    words.extend(["--manifest", manifest.as_str()]);
    let failure = bench
        .execute(&words)
        .expect_err("a family names no one test");
    match &failure.error {
        RunnerPs3Error::Usage(message) => {
            assert!(message.contains("--case fam_probe_one"), "{message}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(failure.error.exit_code(), ExitCode::Usage);
}

#[test]
fn a_case_and_a_manifest_together_are_refused() {
    let mut bench = Bench::new();
    family_on_disk(&bench.scratch);
    let manifest = bench.manifest_arg();
    let mut words = vec!["cleanup"];
    words.extend(OPERATOR);
    words.extend(["--manifest", manifest.as_str(), "--case", CASE]);
    let failure = bench.execute(&words).expect_err("two names for the test");
    assert!(
        matches!(&failure.error, RunnerPs3Error::Usage(m) if m.contains("pass one")),
        "{:?}",
        failure.error
    );
}

#[test]
fn a_case_that_names_a_peek_capture_is_refused_as_holding_no_microtest() {
    let mut bench = Bench::new();
    let peek = bench.scratch.join(MICRO_DIR).join("lv1").join("lv1_probe");
    std::fs::create_dir_all(peek.join("peek").join(PROFILE)).expect("peek capture");
    let mut words = vec!["deploy"];
    words.extend(OPERATOR);
    words.extend(["--case", "lv1_probe"]);
    let failure = bench
        .execute(&words)
        .expect_err("a peek capture has nothing to deploy");
    match &failure.error {
        RunnerPs3Error::Usage(message) => {
            assert!(message.contains("peek capture"), "{message}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_manifest_under_another_file_name_is_refused_before_the_console() {
    let mut bench = Bench::new();
    let renamed = bench.manifest.with_file_name("alt.toml");
    std::fs::copy(&bench.manifest, &renamed).expect("copy");
    let renamed = renamed.display().to_string();
    let mut words = vec!["deploy"];
    words.extend(OPERATOR);
    words.extend(["--manifest", renamed.as_str()]);
    let failure = bench
        .execute(&words)
        .expect_err("the runner would record manifest.toml for a run under alt.toml");
    match &failure.error {
        RunnerPs3Error::Usage(message) => {
            assert!(message.contains("is not a microtest manifest"), "{message}");
        }
        other => panic!("{other:?}"),
    }
    assert!(
        !bench
            .console
            .files
            .keys()
            .any(|path| path.ends_with("/EBOOT.BIN")),
        "nothing was deployed"
    );
}

#[test]
fn a_console_verb_that_names_no_test_asks_for_a_manifest_or_a_case() {
    let mut bench = Bench::new();
    let mut words = vec!["cleanup"];
    words.extend(OPERATOR);
    let failure = bench.execute(&words).expect_err("no test named");
    assert!(
        matches!(&failure.error, RunnerPs3Error::Usage(m) if m.contains("--manifest or --case")),
        "{:?}",
        failure.error
    );
}

//! How a run is held to its reference: the console capture when the
//! microtest has one, and its two emulator baselines when it has none.

use std::fs;

use super::*;
use crate::observation::ObservedOutcome;
use crate::test_support::{obs, region};
use cellgov_testkit::scratch::{scratch, ScratchDir};

fn with_bytes(bytes: &[u8]) -> Observation {
    obs(
        ObservedOutcome::Completed,
        vec![region("r", bytes.to_vec())],
        vec![],
    )
}

fn with_byte(byte: u8) -> Observation {
    with_bytes(&[byte])
}

/// A console manifest whose 8-byte region `r`, at the guest address the
/// test observations use, has one volatile byte, at offset 2, and two
/// identity bytes, at offsets 4 and 5.
const CONSOLE_MANIFEST: &str = r#"
[test]
name = "t"

[observe]
memory_regions = [{ name = "r", addr = 0x10000, size = 8 }]

[expect]
outcome = "completed"

[ps3]
volatile = [{ region = "r", offset = 2, size = 1, reason = "varies by run" }]
identity = [{ region = "r", offset = 4, size = 2, reason = "derived from the console identity" }]
"#;

/// A scratch directory that holds `CONSOLE_MANIFEST` as `manifest.toml`.
fn console_test_dir() -> ScratchDir {
    let dir = scratch();
    fs::write(dir.join("manifest.toml"), CONSOLE_MANIFEST).expect("the manifest is written");
    dir
}

/// A scratch directory that holds the two emulator baselines.
fn baselines_dir(interpreter: &Observation, llvm: &Observation) -> ScratchDir {
    let dir = scratch();
    for (file, observation) in EMULATOR_BASELINES.into_iter().zip([interpreter, llvm]) {
        baseline::save(observation, &dir.join(file)).expect("a baseline is written");
    }
    dir
}

/// The first byte difference that a comparison names, as the region, the
/// offset, the expected byte and the actual byte.
fn first_difference(result: &CompareResult) -> (&str, usize, u8, u8) {
    let first = result
        .memory_divergence
        .as_ref()
        .expect("the comparison names a byte difference");
    (
        first.region.as_str(),
        first.offset,
        first.expected,
        first.actual,
    )
}

#[test]
fn baselines_that_disagree_are_unsettled_and_not_a_divergence_of_the_run() {
    let baselines = [with_byte(1), with_byte(2)];
    let err = judge_emulators("t", &baselines, &with_byte(1)).unwrap_err();
    let (name, divergence) = match err {
        ReferenceCheckError::UnsettledBaselines { name, divergence } => (name, divergence),
        other => panic!("expected UnsettledBaselines, got {other:?}"),
    };
    assert_eq!(name, "t");
    let first = divergence
        .memory_divergence
        .expect("the baselines differ in region r");
    assert_eq!(
        (
            first.region.as_str(),
            first.offset,
            first.expected,
            first.actual
        ),
        ("r", 0, 1, 2),
        "the error carries the second baseline against the first"
    );
}

#[test]
fn a_run_that_differs_from_settled_baselines_is_an_emulator_divergence() {
    let baselines = [with_byte(1), with_byte(1)];
    let err = judge_emulators("t", &baselines, &with_byte(7)).unwrap_err();
    let (name, result) = match err {
        ReferenceCheckError::Emulators { name, result } => (name, result),
        other => panic!("expected Emulators, got {other:?}"),
    };
    assert_eq!(name, "t");
    let first = result
        .memory_divergence
        .expect("the run differs in region r");
    assert_eq!(
        (
            first.region.as_str(),
            first.offset,
            first.expected,
            first.actual
        ),
        ("r", 0, 1, 7),
        "the error carries the run against the first baseline"
    );
}

#[test]
fn a_run_that_equals_settled_baselines_meets_the_reference() {
    let baselines = [with_byte(1), with_byte(1)];
    judge_emulators("t", &baselines, &with_byte(1))
        .expect("a run equal to both baselines meets the reference");
}

#[test]
fn a_difference_in_a_volatile_or_identity_byte_is_not_a_divergence_from_the_console() {
    let cases: [(&str, [u8; 8], [u8; 8]); 2] = [
        (
            "identity bytes",
            [1, 2, 3, 4, 0, 0, 7, 8],
            [1, 2, 3, 4, 0xAA, 0xBB, 7, 8],
        ),
        (
            "a volatile byte",
            [1, 2, 7, 4, 5, 6, 7, 8],
            [1, 2, 9, 4, 5, 6, 7, 8],
        ),
    ];
    let dir = console_test_dir();
    for (case, console, ours) in cases {
        check_console("t", &dir, "p", with_bytes(&console), &with_bytes(&ours))
            .unwrap_or_else(|e| panic!("{case}: {e}"));
    }
}

#[test]
fn a_difference_outside_the_volatile_and_identity_ranges_diverges_from_the_console() {
    // The case, the console bytes, our bytes, and the first difference.
    type Case = (&'static str, [u8; 8], [u8; 8], (usize, u8, u8));
    let cases: [Case; 2] = [
        (
            "a run an identity range holds only in part",
            [1, 2, 3, 4, 0, 0, 7, 8],
            [1, 2, 3, 4, 0xAA, 0xBB, 0xCC, 8],
            (4, 0, 0xAA),
        ),
        (
            "a byte outside every range",
            [1, 2, 3, 4, 5, 6, 7, 8],
            [9, 2, 3, 4, 5, 6, 7, 8],
            (0, 1, 9),
        ),
    ];
    let dir = console_test_dir();
    for (case, console, ours, (offset, expected, actual)) in cases {
        let err = check_console("t", &dir, "p", with_bytes(&console), &with_bytes(&ours))
            .expect_err(case);
        let ReferenceCheckError::Console {
            name,
            profile,
            result,
        } = err
        else {
            panic!("{case}: expected Console, got {err:?}");
        };
        assert_eq!((name.as_str(), profile.as_str()), ("t", "p"), "{case}");
        assert_eq!(
            first_difference(&result),
            ("r", offset, expected, actual),
            "{case}: the error carries the run against the console"
        );
    }
}

#[test]
fn a_console_manifest_that_does_not_load_is_named_with_the_microtest() {
    let dir = scratch();
    let err = check_console("t", &dir, "p", with_byte(1), &with_byte(1)).unwrap_err();
    assert!(
        matches!(&err, ReferenceCheckError::Manifest { name, .. } if name == "t"),
        "expected Manifest for t, got {err:?}"
    );
}

#[test]
fn a_run_that_equals_both_emulator_baselines_meets_the_reference() {
    let dir = baselines_dir(&with_byte(1), &with_byte(1));
    check_emulators("t", &dir, &with_byte(1)).expect("both baseline files are read and match");
}

#[test]
fn a_run_that_differs_from_the_emulator_baseline_files_diverges() {
    let dir = baselines_dir(&with_byte(1), &with_byte(1));
    let err = check_emulators("t", &dir, &with_byte(7)).unwrap_err();
    let ReferenceCheckError::Emulators { name, result } = err else {
        panic!("expected Emulators, got {err:?}");
    };
    assert_eq!(name, "t");
    assert_eq!(first_difference(&result), ("r", 0, 1, 7));
}

#[test]
fn an_emulator_baseline_that_is_missing_names_its_file() {
    for missing in EMULATOR_BASELINES {
        let dir = baselines_dir(&with_byte(1), &with_byte(1));
        fs::remove_file(dir.join(missing)).expect("the baseline is removed");
        let err = check_emulators("t", &dir, &with_byte(1)).unwrap_err();
        assert!(
            matches!(&err, ReferenceCheckError::Baseline { name, file, .. }
                if name == "t" && *file == missing),
            "expected Baseline for {missing}, got {err:?}"
        );
    }
}

/// A microtest `t` with no capture directory, and the scenarios root
/// that holds its two baselines.
fn emulator_only_microtest(interpreter: &Observation, llvm: &Observation) -> ScratchDir {
    let root = scratch();
    fs::create_dir(root.join("t")).expect("the test directory is created");
    let baselines = root.join("scenarios").join("t");
    fs::create_dir_all(&baselines).expect("the baselines directory is created");
    for (file, observation) in EMULATOR_BASELINES.into_iter().zip([interpreter, llvm]) {
        baseline::save(observation, &baselines.join(file)).expect("a baseline is written");
    }
    root
}

#[test]
fn a_microtest_without_a_capture_is_held_to_its_emulator_baselines() {
    let suite = cellgov_micro_suite::micro_suite!();
    let root = emulator_only_microtest(&with_byte(1), &with_byte(1));
    let check = |run: &Observation| {
        check_microtest_reference(
            "t",
            &root.join("t"),
            &suite.profiles_path(),
            &root.join("scenarios"),
            run,
        )
    };
    check(&with_byte(1)).expect("a run equal to the baselines meets the reference");
    let err = check(&with_byte(7)).unwrap_err();
    assert!(
        matches!(&err, ReferenceCheckError::Emulators { name, .. } if name == "t"),
        "expected Emulators for t, got {err:?}"
    );
}

#[test]
fn console_profiles_that_do_not_load_are_named_with_the_microtest() {
    let root = emulator_only_microtest(&with_byte(1), &with_byte(1));
    let err = check_microtest_reference(
        "t",
        &root.join("t"),
        &root.join("no_such_profiles.toml"),
        &root.join("scenarios"),
        &with_byte(1),
    )
    .unwrap_err();
    assert!(
        matches!(&err, ReferenceCheckError::Profiles { name, .. } if name == "t"),
        "expected Profiles for t, got {err:?}"
    );
}

/// `spu_fixed_value` has a console capture under the reference profile
/// and no volatile bytes.
#[test]
fn a_microtest_with_a_capture_is_held_to_the_console_and_not_to_the_baselines() {
    let suite = cellgov_micro_suite::micro_suite!();
    let dir = suite.test_dir("spu_fixed_value").expect("the microtest");
    let profiles = ConsoleProfiles::load(&suite.profiles_path()).expect("the profiles load");
    let MicrotestReference::Hardware(capture) =
        microtest_reference(&dir, &profiles).expect("the capture loads")
    else {
        panic!("spu_fixed_value has a console capture under the reference profile");
    };
    // The scenarios root is empty: a console reference reads no baseline.
    let scenarios = scratch();
    let check = |run: &Observation| {
        check_microtest_reference(
            "spu_fixed_value",
            &dir,
            &suite.profiles_path(),
            &scenarios,
            run,
        )
    };
    check(&capture.observation).expect("the console's own observation meets the reference");

    let mut flipped = capture.observation.clone();
    let region = flipped
        .memory_regions
        .first_mut()
        .expect("the capture has a region");
    region.data[0] ^= 0xFF;
    let err = check(&flipped).unwrap_err();
    let ReferenceCheckError::Console { name, profile, .. } = err else {
        panic!("expected Console, got {err:?}");
    };
    assert_eq!(
        (name.as_str(), profile.as_str()),
        ("spu_fixed_value", profiles.reference.as_str())
    );
}

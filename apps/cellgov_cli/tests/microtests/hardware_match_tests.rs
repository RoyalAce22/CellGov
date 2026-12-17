//! CellGov's payload against the console's: for each bootable microtest
//! with a capture under the reference profile, the bytes CellGov emits
//! equal the bytes the console emitted, except where the manifest
//! declares them volatile or identity. A microtest with a known CellGov defect
//! differs in its listed words and in no other word.

use cellgov_compare::console_profile::ConsoleProfiles;
use cellgov_compare::hardware_capture;
use cellgov_compare::identity_waiver::waive_declared_identity;
use cellgov_compare::manifest;
use cellgov_compare::observation::blank_volatile;
use cellgov_compare::runner_rpcs3::{parse_tty_frame, TtyRegion};
use cellgov_compare::{compare, Classification, CompareMode};

use super::*;

#[test]
fn every_microtest_matches_its_hardware_capture() {
    let suite = cellgov_micro_suite::micro_suite!();
    let profiles =
        ConsoleProfiles::load(&suite.profiles_path()).expect("the tracked profiles load");
    let mut problems = Vec::new();
    let mut compared = Vec::new();
    let captured: Vec<(&Case, PathBuf)> = booted_cases()
        .filter_map(|case| {
            let capture = suite
                .reference_capture_dir(case.name)
                .unwrap_or_else(|e| panic!("{e}"))?;
            Some((case, capture))
        })
        .collect();
    let cases: Vec<&Case> = captured.iter().map(|(case, _)| *case).collect();
    let boots = boot_each(&cases, &["hardware"]);
    for ((case, capture), boots) in captured.into_iter().zip(boots) {
        let m = manifest::load_console(&manifest_path(case.name)).expect("manifest");
        let mut console = hardware_capture::load(&capture, &profiles)
            .unwrap_or_else(|e| panic!("{}: {e}", capture.display()))
            .observation;
        let regions: Vec<TtyRegion> = m
            .observe
            .memory_regions
            .iter()
            .map(|r| TtyRegion {
                name: r.name.clone(),
                offset: r.payload_offset(),
                size: r.size,
                guest_addr: r.addr,
            })
            .collect();
        let booted = &boots[0];
        if let Some(defect) = known_defect(case.name) {
            let console = console_words(case, &capture);
            for problem in held_capture_problems(case, defect, booted, &console, &m) {
                problems.push(format!("{}: {problem}", case.name));
            }
            compared.push(case.name);
            continue;
        }
        let difference = match check_outcome(case, booted) {
            Some(problem) => Some(problem),
            None => match parse_tty_frame(&booted.tty_log, &regions) {
                Err(e) => Some(e.to_string()),
                Ok(ours) => {
                    // Only the regions are compared: the console's
                    // observation is the frame alone, with no outcome or
                    // events to hold against a boot's.
                    let mut cellgov = console.clone();
                    cellgov.memory_regions = ours;
                    blank_volatile(&mut console, &m.ps3.volatile);
                    blank_volatile(&mut cellgov, &m.ps3.volatile);
                    waive_declared_identity(&mut console, &mut cellgov, &m);
                    let result = compare(&console, &cellgov, CompareMode::Memory);
                    (result.classification != Classification::Match).then(|| format!("{result:?}"))
                }
            },
        };
        if let Some(problem) = difference {
            problems.push(format!("{}: {problem}", case.name));
        }
        compared.push(case.name);
    }
    let mut expected = capture_gaps::expected_captures(suite.dir(), CASES);
    expected.retain(|name| boots_here(name));
    assert_eq!(
        compared, expected,
        "the cases with a capture under {}: every case ps3_gaps.tsv does not name",
        profiles.reference
    );
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The capture check's problems for a case with a known defect: each
/// word that differs from the console's and that `defect` does not
/// list, and each listed word that no longer differs.
fn held_capture_problems(
    case: &Case,
    defect: &KnownDefect,
    booted: &Observation,
    console: &[u32],
    m: &manifest::ConsoleManifest,
) -> Vec<String> {
    if let Some(problem) = check_outcome(case, booted) {
        return vec![problem];
    }
    let ours = cgov_words(case, &booted.tty_log);
    capture_word_problems(
        case,
        defect.words,
        &ours,
        console,
        &volatile_payload_ranges(m),
    )
}

/// The capture check's problems for `case`'s payload `ours` once its
/// `listed` words are allowed: the length error, or each unlisted word
/// that differs from the `console`'s and each listed word outside the
/// `volatile` byte ranges that no longer differs.
pub(super) fn capture_word_problems(
    case: &Case,
    listed: &[(u32, &[usize])],
    ours: &[u32],
    console: &[u32],
    volatile: &[std::ops::Range<u64>],
) -> Vec<String> {
    match words_against_console(case, ours, console, volatile) {
        Err(problem) => vec![problem],
        Ok(mismatches) => unlisted_and_stale(case, listed, &mismatches, |index| {
            !word_is_volatile(index, volatile)
        }),
    }
}

/// Each of the boot's payload words `ours` that differs from the
/// console's word, outside the `volatile` byte ranges.
///
/// The result is the error when the two payloads differ in length.
fn words_against_console(
    case: &Case,
    ours: &[u32],
    console: &[u32],
    volatile: &[std::ops::Range<u64>],
) -> Result<Vec<WordMismatch>, String> {
    if ours.len() != console.len() {
        return Err(format!(
            "payload is {} words, the console's is {}",
            ours.len(),
            console.len()
        ));
    }
    Ok(ours
        .iter()
        .zip(console)
        .enumerate()
        .filter(|&(index, (ours, console))| ours != console && !word_is_volatile(index, volatile))
        .map(|(index, (ours, console))| WordMismatch {
            index,
            problem: format!(
                "{}: the console emitted 0x{console:08x}, CellGov 0x{ours:08x}",
                case.fields.get(index).map_or("?", |field| field.0)
            ),
        })
        .collect())
}

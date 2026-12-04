//! Every committed console capture reproduces: for each
//! capture directory of a microtest or a family case, the capture loads with every
//! check the reference lookup makes, and `convert` on its frame
//! reproduces its `observation.json` byte for byte.
//!
//! The changes this must refuse (a changed frame byte, a capture moved
//! under another profile, an observation its frame does not produce)
//! are measured on synthetic captures in the crate's capture tests, so
//! this target stays a real check while few or no captures are
//! committed.

use std::path::PathBuf;

use cellgov_micro_suite::SuiteEntry;
use cellgov_observation::console_profile::ConsoleProfiles;
use cellgov_observation::hardware_capture::capture_directories;
use runner_ps3::capture::replay;

/// Every capture directory of a microtest or a family case, one per
/// profile, with its entry. A file where a capture directory belongs
/// fails the target here: it is a capture no lookup would ever read.
fn committed_captures() -> Vec<(PathBuf, SuiteEntry)> {
    let mut captures = Vec::new();
    let tests = cellgov_micro_suite::micro_suite!()
        .microtests()
        .unwrap_or_else(|e| panic!("{e}"));
    for test in tests {
        let dirs = capture_directories(&test).unwrap_or_else(|e| panic!("{e}"));
        for capture in dirs {
            captures.push((capture, test.clone()));
        }
    }
    captures
}

#[test]
fn every_committed_capture_replays_from_its_frame() {
    let profiles = ConsoleProfiles::load(&cellgov_micro_suite::micro_suite!().profiles_path())
        .expect("the tracked profiles load");
    let captures = committed_captures();
    let mut problems = Vec::new();
    for (capture, entry) in &captures {
        if let Err(error) = replay(capture, entry, &profiles) {
            problems.push(format!("  {}: {error}", capture.display()));
        }
    }
    assert!(
        problems.is_empty(),
        "{} of {} committed captures do not replay:\n{}",
        problems.len(),
        captures.len(),
        problems.join("\n")
    );
}

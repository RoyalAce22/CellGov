//! Convention guard: every microtest builds through the shared build
//! driver, `support/common/build_microtest.sh`, unless this file lists its
//! build as bespoke.
//!
//! A change to the build recipe then edits the driver once. A test
//! whose `build.sh` copies the recipe instead does not take that change.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

/// The `build.sh` line that runs the driver.
const DRIVER_LINE: &str = ". \"${COMMON:-/src/../../support/common}/build_microtest.sh\"";

/// The driver, relative to the suite directory.
const DRIVER: &str = "support/common/build_microtest.sh";

/// The tests whose `build.sh` does not run the driver, each with the
/// step the driver's settings cannot express.
const BESPOKE: &[(&str, &str)] = &[(
    "process_spawn_wait",
    "two PPU programs, the child wrapped as an SCE SELF, and a console child",
)];

/// Floor on the build scripts the guard reads. A walk that finds fewer is
/// broken.
const MIN_BUILD_SCRIPTS: usize = 100;

/// The directory of every microtest that has a `build.sh`, a family's
/// once.
fn build_dirs() -> Vec<PathBuf> {
    let dirs: BTreeSet<PathBuf> = cellgov_micro_suite::micro_suite!()
        .microtests()
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .map(|entry| entry.dir)
        .filter(|dir| dir.join("build.sh").is_file())
        .collect();
    dirs.into_iter().collect()
}

/// What is wrong with one `build.sh`, or `None`: a script runs the
/// driver exactly once unless it is bespoke, and a bespoke one never does.
fn script_problem(script: &str, bespoke: bool) -> Option<String> {
    let runs = script.lines().filter(|l| l.trim() == DRIVER_LINE).count();
    match (bespoke, runs) {
        (false, 1) | (true, 0) => None,
        (false, n) => Some(format!("runs `{DRIVER_LINE}` {n} times, not once")),
        (true, _) => Some("runs the driver but is listed as bespoke".to_string()),
    }
}

#[test]
fn script_problem_names_a_missing_a_doubled_and_a_misfiled_driver_line() {
    let once = format!("#!/bin/sh\nset -e\n{DRIVER_LINE}\n");
    assert_eq!(script_problem(&once, false), None);
    let crlf_indented = format!("#!/bin/sh\r\n  {DRIVER_LINE}\r\n");
    assert_eq!(script_problem(&crlf_indented, false), None);

    let none = "#!/bin/sh\nmake\n";
    let commented = format!("#!/bin/sh\n# {DRIVER_LINE}\n");
    let twice = format!("{DRIVER_LINE}\n{DRIVER_LINE}\n");
    for (script, n) in [(none.to_string(), 0), (commented, 0), (twice.clone(), 2)] {
        assert_eq!(
            script_problem(&script, false),
            Some(format!("runs `{DRIVER_LINE}` {n} times, not once")),
            "{script:?}"
        );
    }

    assert_eq!(script_problem(none, true), None);
    assert_eq!(
        script_problem(&once, true),
        Some("runs the driver but is listed as bespoke".to_string())
    );
    assert_eq!(
        script_problem(&twice, true),
        Some("runs the driver but is listed as bespoke".to_string())
    );
}

#[test]
fn every_build_script_runs_the_driver_unless_it_is_bespoke() {
    let suite = cellgov_micro_suite::micro_suite!();
    let driver = suite.dir().join(DRIVER);
    assert!(driver.is_file(), "{} is missing", driver.display());
    let dirs = build_dirs();
    assert!(
        dirs.len() >= MIN_BUILD_SCRIPTS,
        "only {} build scripts found under {}",
        dirs.len(),
        suite.dir().display()
    );
    let mut bespoke_seen = BTreeSet::new();
    let mut problems = Vec::new();
    for dir in &dirs {
        let id = dir
            .file_name()
            .expect("a microtest directory has a name")
            .to_string_lossy()
            .into_owned();
        let path = dir.join("build.sh");
        let script = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let bespoke = BESPOKE.iter().any(|(name, _)| *name == id);
        if bespoke {
            bespoke_seen.insert(id.clone());
        }
        if let Some(problem) = script_problem(&script, bespoke) {
            problems.push(format!("  {}: {problem}", path.display()));
        }
    }
    for (name, _) in BESPOKE {
        if !bespoke_seen.contains(*name) {
            problems.push(format!("  {name}: listed as bespoke but has no build.sh"));
        }
    }
    assert!(
        problems.is_empty(),
        "build scripts and the driver disagree:\n{}",
        problems.join("\n")
    );
}

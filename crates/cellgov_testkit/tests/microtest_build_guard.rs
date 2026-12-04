//! Convention guard: every microtest builds through the shared build
//! driver, `common/build_microtest.sh`, unless its build is listed as
//! bespoke here.
//!
//! A change to the build recipe then edits the driver once. A test
//! whose `build.sh` copies the recipe instead does not take that change.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

/// The `build.sh` line that runs the driver.
const DRIVER_LINE: &str = ". \"${COMMON:-/src/../common}/build_microtest.sh\"";

/// The driver, relative to the suite directory.
const DRIVER: &str = "common/build_microtest.sh";

/// The tests whose `build.sh` does not run the driver, each with the
/// step the driver's settings cannot express.
const BESPOKE: &[(&str, &str)] = &[(
    "process_spawn_wait",
    "two PPU programs, the child wrapped as an SCE SELF, and a console child",
)];

/// Floor on the build scripts read, so a walk that finds nothing reads
/// as broken rather than as a tidied tree.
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
        let runs = script.lines().filter(|l| l.trim() == DRIVER_LINE).count();
        let bespoke = BESPOKE.iter().any(|(name, _)| *name == id);
        if bespoke {
            bespoke_seen.insert(id.clone());
        }
        match (bespoke, runs) {
            (false, 1) | (true, 0) => {}
            (false, n) => problems.push(format!(
                "  {}: runs `{DRIVER_LINE}` {n} times, not once",
                path.display()
            )),
            (true, _) => problems.push(format!(
                "  {}: runs the driver but is listed as bespoke",
                path.display()
            )),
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

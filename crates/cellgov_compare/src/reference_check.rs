//! Holds a microtest's CellGov run to its reference. The reference is
//! the console capture under the reference profile when one is
//! committed, and the two emulator baselines when none is.

use std::path::Path;

use crate::baseline::{self, BaselineError};
use crate::console_profile::{ConsoleProfileError, ConsoleProfiles};
use crate::hardware_capture::{microtest_reference, HardwareCaptureError, MicrotestReference};
use crate::identity_waiver::waive_declared_identity;
use crate::manifest::{self, ManifestError};
use crate::observation::{blank_volatile, Observation};
use crate::{compare, compare_multi, Classification, CompareMode, CompareResult};

/// The emulator baseline files that a microtest without a console
/// capture must match, in its scenario directory.
const EMULATOR_BASELINES: [&str; 2] = ["rpcs3_interpreter.json", "rpcs3_llvm.json"];

/// Why a microtest's CellGov run does not meet its reference. Each
/// message names the microtest and the reference it was held to.
#[derive(Debug, thiserror::Error)]
pub enum ReferenceCheckError {
    /// The console profiles file does not load.
    #[error("{name}: the console profiles do not load: {source}")]
    Profiles {
        /// The microtest ID.
        name: String,
        /// The load failure.
        #[source]
        source: ConsoleProfileError,
    },
    /// The console capture under the reference profile does not load.
    #[error("{name}: the console capture does not load: {source}")]
    Capture {
        /// The microtest ID.
        name: String,
        /// The load failure.
        #[source]
        source: HardwareCaptureError,
    },
    /// The microtest's manifest does not load.
    #[error("{name}: {source}")]
    Manifest {
        /// The microtest ID.
        name: String,
        /// The load failure.
        #[source]
        source: ManifestError,
    },
    /// An emulator baseline does not load.
    #[error("{name}: {file}: {source}")]
    Baseline {
        /// The microtest ID.
        name: String,
        /// The baseline file name.
        file: &'static str,
        /// The load failure.
        #[source]
        source: BaselineError,
    },
    /// The run differs in memory from the console capture.
    #[error("{name} diverges from its reference, the console capture under {profile}: {result:?}")]
    Console {
        /// The microtest ID.
        name: String,
        /// The reference profile name.
        profile: String,
        /// The comparison against the capture.
        result: Box<CompareResult>,
    },
    /// The run differs in memory from the two emulator baselines.
    #[error(
        "{name} diverges from its reference, the two emulator baselines (no console capture yet): {result:?}"
    )]
    Emulators {
        /// The microtest ID.
        name: String,
        /// The comparison against the first baseline.
        result: Box<CompareResult>,
    },
    /// The two emulator baselines differ in memory from each other, so
    /// they give no reference and the run is not compared.
    #[error(
        "{name}: the two emulator baselines disagree, so the run has no reference (no console capture yet): {divergence:?}"
    )]
    UnsettledBaselines {
        /// The microtest ID.
        name: String,
        /// The comparison of the second baseline against the first.
        divergence: Box<CompareResult>,
    },
}

/// Check `cellgov` against the reference of microtest `name` in memory.
///
/// - When `test_dir` holds a capture under the reference profile in
///   `profiles_path`, the check blanks the volatile bytes of both sides,
///   waives each difference inside an identity range, and compares
///   them.
/// - Otherwise, `cellgov` must match both emulator baselines under
///   `scenarios_root/<name>/`.
///
/// # Errors
///
/// Returns a [`ReferenceCheckError`] when an input does not load or the
/// run diverges from its reference.
pub fn check_microtest_reference(
    name: &str,
    test_dir: &Path,
    profiles_path: &Path,
    scenarios_root: &Path,
    cellgov: &Observation,
) -> Result<(), ReferenceCheckError> {
    let profiles =
        ConsoleProfiles::load(profiles_path).map_err(|source| ReferenceCheckError::Profiles {
            name: name.to_owned(),
            source,
        })?;
    let reference = microtest_reference(test_dir, &profiles).map_err(|source| {
        ReferenceCheckError::Capture {
            name: name.to_owned(),
            source,
        }
    })?;
    match reference {
        MicrotestReference::Hardware(capture) => check_console(
            name,
            test_dir,
            &profiles.reference,
            capture.observation,
            cellgov,
        ),
        MicrotestReference::EmulatorOnly => {
            check_emulators(name, &scenarios_root.join(name), cellgov)
        }
    }
}

fn check_console(
    name: &str,
    test_dir: &Path,
    profile: &str,
    mut console: Observation,
    cellgov: &Observation,
) -> Result<(), ReferenceCheckError> {
    let m = manifest::load_console(&test_dir.join("manifest.toml")).map_err(|source| {
        ReferenceCheckError::Manifest {
            name: name.to_owned(),
            source,
        }
    })?;
    let mut ours = cellgov.clone();
    blank_volatile(&mut console, &m.ps3.volatile);
    blank_volatile(&mut ours, &m.ps3.volatile);
    waive_declared_identity(&mut console, &mut ours, &m);
    let result = compare(&console, &ours, CompareMode::Memory);
    if result.classification == Classification::Match {
        return Ok(());
    }
    Err(ReferenceCheckError::Console {
        name: name.to_owned(),
        profile: profile.to_owned(),
        result: Box::new(result),
    })
}

fn check_emulators(
    name: &str,
    baselines: &Path,
    cellgov: &Observation,
) -> Result<(), ReferenceCheckError> {
    let mut observations = Vec::with_capacity(EMULATOR_BASELINES.len());
    for file in EMULATOR_BASELINES {
        let obs = baseline::load(&baselines.join(file)).map_err(|source| {
            ReferenceCheckError::Baseline {
                name: name.to_owned(),
                file,
                source,
            }
        })?;
        observations.push(obs);
    }
    judge_emulators(name, &observations, cellgov)
}

/// Hold `cellgov` to the loaded emulator `baselines`. Baselines that
/// disagree with each other give `UnsettledOracle`. The run is then
/// not compared, and the error keeps the baseline comparison.
fn judge_emulators(
    name: &str,
    baselines: &[Observation],
    cellgov: &Observation,
) -> Result<(), ReferenceCheckError> {
    let result = compare_multi(baselines, cellgov, CompareMode::Memory);
    if result.classification == Classification::Match {
        return Ok(());
    }
    let name = name.to_owned();
    Err(match result.oracle_divergence {
        Some(divergence) => ReferenceCheckError::UnsettledBaselines {
            name,
            divergence: Box::new(divergence),
        },
        None => ReferenceCheckError::Emulators {
            name,
            result: Box::new(result.cellgov_result.expect(
                "invariant: baselines that settle give a comparison of the run against the first",
            )),
        },
    })
}

#[cfg(test)]
#[path = "tests/reference_check_tests.rs"]
mod tests;

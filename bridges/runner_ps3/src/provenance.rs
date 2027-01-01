//! The capture's provenance record: the console identity, the hashes of
//! what the runner deployed and fetched, and the one wall-clock read
//! the runner makes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use cellgov_log::date::rfc3339;
use cellgov_observation::hardware_capture::{
    sha256_hex, ArtifactHashes, CaptureProvenance, ConsoleFacts, FrameFacts, HarnessFacts,
    MicrotestFacts, TransportFacts, CAPTURE_PROVENANCE_SCHEMA, FRAME_FILE,
};

use crate::error::RunnerPs3Error;

/// The transport every capture this runner takes goes through.
pub const TRANSPORT_KIND: &str = "webman-filedrop";

/// What a capture's provenance is built from.
#[derive(Debug, Clone)]
pub struct CaptureInputs {
    /// The microtest name.
    pub name: String,
    /// The manifest file.
    pub manifest: PathBuf,
    /// Each source file, by its path relative to the microtest, the
    /// shared build inputs under `../../support/common/` included.
    pub sources: Vec<(String, PathBuf)>,
    /// `build/ps3/EBOOT.BIN`.
    pub eboot: PathBuf,
    /// `build/ps3/<name>.elf`.
    pub ps3_elf: PathBuf,
    /// `build/<name>.elf`, the reference the emulators run.
    pub reference_elf: PathBuf,
    /// Each file deployed beside the EBOOT, by name.
    pub siblings: Vec<(String, PathBuf)>,
    /// `build/ps3/PARAM.SFO`.
    pub param_sfo: PathBuf,
    /// Where the console wrote the frame.
    pub result_path: String,
    /// The reconciled console facts.
    pub console: ConsoleFacts,
    /// The revision the runner was built from.
    pub harness_revision: String,
    /// Why this capture replaces an earlier one, when it does.
    pub recapture_reason: Option<String>,
}

fn hash_file(path: &Path) -> Result<String, RunnerPs3Error> {
    std::fs::read(path)
        .map(|bytes| sha256_hex(&bytes))
        .map_err(|source| RunnerPs3Error::LocalRead {
            path: path.to_path_buf(),
            source,
        })
}

fn hash_all(files: &[(String, PathBuf)]) -> Result<BTreeMap<String, String>, RunnerPs3Error> {
    files
        .iter()
        .map(|(name, path)| Ok((name.clone(), hash_file(path)?)))
        .collect()
}

/// The record for `frame`, taken at `captured_at`.
///
/// # Errors
///
/// [`RunnerPs3Error::LocalRead`] naming the first input file the runner
/// cannot read.
pub fn build(
    inputs: &CaptureInputs,
    frame: &[u8],
    captured_at: String,
) -> Result<CaptureProvenance, RunnerPs3Error> {
    let frame_sha256 = sha256_hex(frame);
    let bytes = frame.len() as u64;
    let sources = hash_all(&inputs.sources)?;
    let siblings = hash_all(&inputs.siblings)?;
    Ok(CaptureProvenance {
        schema: CAPTURE_PROVENANCE_SCHEMA,
        capture_id: CaptureProvenance::capture_id(&inputs.name, &frame_sha256),
        captured_at,
        console: inputs.console.clone(),
        transport: TransportFacts {
            kind: TRANSPORT_KIND.to_string(),
        },
        harness: HarnessFacts {
            runner: env!("CARGO_PKG_NAME").to_string(),
            revision: inputs.harness_revision.clone(),
            link: format!(
                "{}/commit/{}",
                env!("CARGO_PKG_REPOSITORY"),
                inputs.harness_revision
            ),
        },
        microtest: MicrotestFacts {
            name: inputs.name.clone(),
            manifest_sha256: hash_file(&inputs.manifest)?,
            sources,
        },
        artifacts: ArtifactHashes {
            eboot_sha256: hash_file(&inputs.eboot)?,
            ps3_elf_sha256: hash_file(&inputs.ps3_elf)?,
            reference_elf_sha256: hash_file(&inputs.reference_elf)?,
            siblings,
            param_sfo_sha256: hash_file(&inputs.param_sfo)?,
        },
        frame: FrameFacts {
            file: FRAME_FILE.to_string(),
            sha256: frame_sha256.clone(),
            bytes,
            result_path: inputs.result_path.clone(),
        },
        digest: format!("{frame_sha256}  micro:{}  {bytes}", inputs.name),
        recapture_reason: inputs.recapture_reason.clone(),
    })
}

/// Returns an RFC 3339 UTC capture timestamp to the second.
/// Waiting and ordering use no wall-clock timestamp.
///
/// # Errors
///
/// [`RunnerPs3Error::HostClock`] if the time precedes 1970.
pub fn now_rfc3339() -> Result<String, RunnerPs3Error> {
    since_epoch(SystemTime::now())
}

fn since_epoch(now: SystemTime) -> Result<String, RunnerPs3Error> {
    now.duration_since(UNIX_EPOCH)
        .map(|elapsed| rfc3339(elapsed.as_secs()))
        .map_err(|_| RunnerPs3Error::HostClock)
}

#[cfg(test)]
#[path = "tests/provenance_tests.rs"]
mod tests;

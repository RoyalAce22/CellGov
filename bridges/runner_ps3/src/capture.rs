//! From the fetched frame to the committed capture: the CGOV frame
//! parsed against the manifest's regions into an observation whose
//! runner is the console's, the capture loop that produces the four
//! committed files, and the replay that reproduces a committed
//! observation from its frame.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cellgov_observation::console_profile::{ConsoleProfileError, ConsoleProfiles};
use cellgov_observation::frame::{parse_frame, FrameRegion, FRAME_MAGIC};
use cellgov_observation::hardware_capture::{
    self, CaptureProvenance, ConsoleFacts, FRAME_FILE, OBSERVATION_FILE, PROVENANCE_FILE,
    RUNNER_PS3_CEX,
};
use cellgov_observation::identity::RunIdentity;
use cellgov_observation::manifest::{self, ConsoleManifest};
use cellgov_observation::micro_suite::{SuiteEntry, COMMON_FROM_TEST};
use cellgov_observation::observation::{
    first_unblanked, Observation, ObservationMetadata, ObservedOutcome,
};

use crate::deploy::{self, Package};
use crate::error::{write_local, RunnerPs3Error};
use crate::provenance::{self, CaptureInputs};
use crate::run::{self, ConsoleOps, Target};
use crate::transcript::Transcript;

/// The CGOV frame header: the magic and the big-endian payload length.
const FRAME_HEADER: usize = 8;

/// Refuse anything but one whole CGOV frame: the magic, a big-endian
/// payload length, and exactly that many payload bytes.
///
/// # Errors
///
/// [`RunnerPs3Error::Frame`] naming what is wrong.
pub fn check_frame(bytes: &[u8]) -> Result<(), RunnerPs3Error> {
    let Some((header, payload)) = bytes.split_at_checked(FRAME_HEADER) else {
        return Err(RunnerPs3Error::Frame(format!(
            "{} bytes is shorter than the {FRAME_HEADER}-byte header",
            bytes.len()
        )));
    };
    if &header[..4] != FRAME_MAGIC.as_slice() {
        return Err(RunnerPs3Error::Frame(
            "the bytes do not open with the CGOV magic".to_string(),
        ));
    }
    let stated = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
    if payload.len() as u64 != u64::from(stated) {
        return Err(RunnerPs3Error::Frame(format!(
            "the header states a {stated}-byte payload but {} bytes follow it",
            payload.len()
        )));
    }
    Ok(())
}

/// Zero each `[ps3] identity` range of `manifest` in `frame`, one whole
/// CGOV frame, so that no console identity reaches a committed file.
///
/// # Errors
///
/// [`RunnerPs3Error::Frame`] for a range that the frame does not hold.
pub fn blank_identity(frame: &mut [u8], manifest: &ConsoleManifest) -> Result<(), RunnerPs3Error> {
    for (index, range) in manifest.ps3.identity.iter().enumerate() {
        let span = manifest
            .observe
            .memory_regions
            .iter()
            .find(|region| region.name == range.region)
            .and_then(|region| {
                let start = (FRAME_HEADER as u64)
                    .checked_add(region.payload_offset())?
                    .checked_add(range.offset)?;
                let end = start.checked_add(range.size)?;
                Some(usize::try_from(start).ok()?..usize::try_from(end).ok()?)
            })
            .and_then(|span| frame.get_mut(span));
        let Some(span) = span else {
            return Err(RunnerPs3Error::Frame(format!(
                "the frame does not hold identity range {index} of region {:?}",
                range.region
            )));
        };
        span.fill(0);
    }
    Ok(())
}

/// The manifest's regions as positions in the frame payload: each
/// region sits at its [`MemoryRegionSpec::payload_offset`], and the
/// observation reports it at its `addr`, the guest address CellGov's
/// own run reads it from.
///
/// [`MemoryRegionSpec::payload_offset`]: cellgov_observation::manifest::MemoryRegionSpec::payload_offset
///
/// # Errors
///
/// [`RunnerPs3Error::Usage`] for a manifest with no region, a region
/// outside space 0, an empty region, or two regions of one name.
pub fn payload_regions(manifest: &ConsoleManifest) -> Result<Vec<FrameRegion>, RunnerPs3Error> {
    let regions = &manifest.observe.memory_regions;
    let bad = |what: String| RunnerPs3Error::Usage(format!("manifest [observe]: {what}"));
    if regions.is_empty() {
        return Err(bad(
            "declares no region, so the observation would match anything".to_string(),
        ));
    }
    let mut seen = BTreeSet::new();
    for region in regions {
        if region.space != 0 {
            return Err(bad(format!(
                "region {} names space {}; a console run is one process",
                region.name, region.space
            )));
        }
        if region.size == 0 {
            return Err(bad(format!("region {} declares zero bytes", region.name)));
        }
        if !seen.insert(region.name.as_str()) {
            return Err(bad(format!("region {} is declared twice", region.name)));
        }
    }
    Ok(regions
        .iter()
        .map(|region| FrameRegion {
            name: region.name.clone(),
            offset: region.payload_offset(),
            size: region.size,
            guest_addr: region.addr,
        })
        .collect())
}

/// The observation the frame at `frame_path` converts to under
/// `manifest`, from a console running `firmware`.
///
/// # Errors
///
/// [`RunnerPs3Error::LocalRead`] for an unreadable frame,
/// [`RunnerPs3Error::Frame`] for anything but one whole frame that
/// holds every region, and a [`payload_regions`] refusal.
pub fn frame_to_observation(
    frame_path: &Path,
    manifest: &ConsoleManifest,
    firmware: &str,
) -> Result<Observation, RunnerPs3Error> {
    observation_of_frame(&read_frame(frame_path)?, manifest, firmware)
}

fn read_frame(frame_path: &Path) -> Result<Vec<u8>, RunnerPs3Error> {
    std::fs::read(frame_path).map_err(|source| RunnerPs3Error::LocalRead {
        path: frame_path.to_path_buf(),
        source,
    })
}

/// The observation that the frame `bytes` converts to under `manifest`.
fn observation_of_frame(
    bytes: &[u8],
    manifest: &ConsoleManifest,
    firmware: &str,
) -> Result<Observation, RunnerPs3Error> {
    check_frame(bytes)?;
    let regions = payload_regions(manifest)?;
    let memory_regions =
        parse_frame(bytes, &regions).map_err(|e| RunnerPs3Error::Frame(e.to_string()))?;
    Ok(Observation {
        outcome: ObservedOutcome::Completed,
        memory_regions,
        events: Vec::new(),
        state_hashes: None,
        metadata: ObservationMetadata {
            runner: RUNNER_PS3_CEX.to_string(),
            steps: None,
        },
        tty_log: Vec::new(),
        identity: RunIdentity::default(),
        runner_firmware: Some(firmware.to_string()),
    })
}

/// An observation as the committed file holds it.
///
/// # Errors
///
/// [`RunnerPs3Error::Serialize`] when JSON refuses a value.
pub fn observation_json(observation: &Observation) -> Result<String, RunnerPs3Error> {
    Ok(serde_json::to_string_pretty(observation)?)
}

/// The firmware of tracked profile `claimed`.
///
/// # Errors
///
/// [`RunnerPs3Error::Profile`] when the profiles file does not track it.
pub fn profile_firmware(
    profiles: &ConsoleProfiles,
    claimed: &str,
) -> Result<String, RunnerPs3Error> {
    profiles
        .profile
        .get(claimed)
        .map(|profile| profile.firmware.clone())
        .ok_or_else(|| {
            ConsoleProfileError::UnknownProfile {
                claimed: claimed.to_string(),
                known: profiles
                    .profile
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
            }
            .into()
        })
}

/// The offline `convert` verb: the observation the frame at `frame_path`
/// converts to under the manifest at `manifest_path` and the tracked
/// profile `claimed`. The observation holds zeros in each identity
/// range of the manifest.
///
/// # Errors
///
/// A manifest, profile, [`blank_identity`] or [`frame_to_observation`]
/// error.
pub fn convert(
    frame_path: &Path,
    manifest_path: &Path,
    profiles: &ConsoleProfiles,
    claimed: &str,
) -> Result<Observation, RunnerPs3Error> {
    let manifest = manifest::load_console(manifest_path)?;
    let firmware = profile_firmware(profiles, claimed)?;
    let mut frame = read_frame(frame_path)?;
    check_frame(&frame)?;
    blank_identity(&mut frame, &manifest)?;
    observation_of_frame(&frame, &manifest, &firmware)
}

/// Reproduce the committed capture in `capture_dir` (a
/// `ps3/<profile>/` directory, or a family case's `ps3/<profile>/<case ID>/`)
/// under the manifest the runner reads for `entry`:
/// the capture loads with every check the reference lookup makes, names
/// the entry's test, its frame holds only zeros in the identity ranges,
/// and its frame converts to its committed
/// `observation.json` byte for byte.
///
/// # Errors
///
/// [`RunnerPs3Error::Capture`] for a capture that does not load,
/// [`RunnerPs3Error::Frame`] for one whose observation does not
/// reproduce, that names another test, or whose frame holds a nonzero
/// byte in an identity range, and a manifest or conversion
/// error.
pub fn replay(
    capture_dir: &Path,
    entry: &SuiteEntry,
    profiles: &ConsoleProfiles,
) -> Result<(), RunnerPs3Error> {
    let capture = hardware_capture::load(capture_dir, profiles)?;
    let manifest = manifest::load_console_entry(entry)?;
    if capture.provenance.microtest.name != manifest.test.name {
        return Err(RunnerPs3Error::Frame(format!(
            "{} records test {:?} but its manifest is {:?}",
            capture_dir.display(),
            capture.provenance.microtest.name,
            manifest.test.name
        )));
    }
    let observation = frame_to_observation(
        &capture_dir.join(FRAME_FILE),
        &manifest,
        &capture.provenance.console.firmware,
    )?;
    if let Some((region, offset)) = first_unblanked(&observation, &manifest.ps3.identity) {
        return Err(RunnerPs3Error::Frame(format!(
            "{} holds a nonzero byte at offset {offset} of region {region:?}, inside an identity range",
            capture_dir.join(FRAME_FILE).display()
        )));
    }
    let committed_path = capture_dir.join(OBSERVATION_FILE);
    let committed = std::fs::read(&committed_path).map_err(|source| RunnerPs3Error::LocalRead {
        path: committed_path.clone(),
        source,
    })?;
    if observation_json(&observation)?.as_bytes() != committed.as_slice() {
        return Err(RunnerPs3Error::Frame(format!(
            "{} does not reproduce from its frame",
            committed_path.display()
        )));
    }
    Ok(())
}

/// One capture's settings, from the command line and the manifest.
#[derive(Debug, Clone)]
pub struct CapturePlan {
    /// The microtest: its directory, ID and build directory.
    pub entry: SuiteEntry,
    /// The manifest, as the console runner reads it.
    pub manifest: ConsoleManifest,
    /// The directory the four files go to.
    pub out: PathBuf,
    /// The revision the runner was built from.
    pub harness_revision: String,
    /// The wait between polls for the result, in milliseconds.
    pub poll_ms: u64,
    /// Whether the run may remove an existing game directory of the appid.
    pub reclaim: bool,
    /// Whether to leave the package on the console after the run.
    pub keep_deployed: bool,
    /// `--recapture --reason`: why this capture replaces the one in
    /// `out`. `None` refuses an existing `out`.
    pub recapture_reason: Option<String>,
    /// The command that clears the console, for refusals.
    pub clear_with: String,
}

impl CapturePlan {
    /// The console paths this plan deploys to and reads from.
    pub fn target(&self) -> Target {
        Target::of(&self.manifest)
    }
}

/// The directory the runner converts a capture in before it reaches `out`:
/// `out` with `.staging` after its name, beside it.
fn staging_dir(out: &Path) -> PathBuf {
    let mut name = out.file_name().unwrap_or_default().to_os_string();
    name.push(".staging");
    out.with_file_name(name)
}

/// Every file under `dir` except `build/` and the capture directories,
/// by path relative to `dir` with `/` separators, the manifest aside.
fn source_files(dir: &Path) -> Result<Vec<(String, PathBuf)>, RunnerPs3Error> {
    let mut out = Vec::new();
    let mut pending = vec![(String::new(), dir.to_path_buf())];
    while let Some((prefix, here)) = pending.pop() {
        let entries = std::fs::read_dir(&here).map_err(|source| RunnerPs3Error::LocalRead {
            path: here.clone(),
            source,
        })?;
        for entry in entries {
            let entry = entry.map_err(|source| RunnerPs3Error::LocalRead {
                path: here.clone(),
                source,
            })?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let relative = format!("{prefix}{name}");
            let path = entry.path();
            if path.is_dir() {
                if !(prefix.is_empty()
                    && (name == "build" || name == hardware_capture::CAPTURE_DIR))
                {
                    pending.push((format!("{relative}/"), path));
                }
            } else if relative != "manifest.toml" {
                out.push((relative, path));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The shared build inputs every microtest build reads, the common
/// directory at [`COMMON_FROM_TEST`], each keyed by its path relative to
/// the test directory.
///
/// # Errors
///
/// [`RunnerPs3Error::NoSharedInputs`] when the common directory is
/// absent. The build read the shared inputs, so a record without them
/// would be false.
fn common_files(test_dir: &Path) -> Result<Vec<(String, PathBuf)>, RunnerPs3Error> {
    let common = test_dir.join(COMMON_FROM_TEST);
    if !common.is_dir() {
        return Err(RunnerPs3Error::NoSharedInputs {
            test_dir: test_dir.to_path_buf(),
            common,
        });
    }
    Ok(source_files(&common)?
        .into_iter()
        .map(|(relative, path)| (format!("{COMMON_FROM_TEST}/{relative}"), path))
        .collect())
}

/// What the provenance record names: the test, its build inputs and
/// package, the result path, the console and the harness.
fn capture_inputs(
    plan: &CapturePlan,
    package: &Package,
    facts: &ConsoleFacts,
    target: &Target,
) -> Result<CaptureInputs, RunnerPs3Error> {
    Ok(CaptureInputs {
        name: plan.manifest.test.name.clone(),
        manifest: plan.entry.manifest_path(),
        sources: [
            source_files(&package.test_dir)?,
            common_files(&package.test_dir)?,
        ]
        .concat(),
        eboot: package.eboot.clone(),
        ps3_elf: package.ps3_elf.clone(),
        reference_elf: package.reference_elf.clone(),
        siblings: package.siblings.clone(),
        param_sfo: package.param_sfo.clone(),
        result_path: target.result_path.clone(),
        console: facts.clone(),
        harness_revision: plan.harness_revision.clone(),
        recapture_reason: plan.recapture_reason.clone(),
    })
}

/// A capture written to the staging directory, ready to commit.
struct Staged {
    frame: Vec<u8>,
    /// The observation as JSON.
    observation: String,
    record: CaptureProvenance,
    /// The provenance record as JSON.
    record_json: String,
}

/// Stamp the capture with `now()`, blank the frame's identity ranges,
/// write the frame to `staging`, and build the observation and the
/// provenance from it. The provenance hash names the blanked bytes,
/// the bytes the capture commits.
fn stage(
    mut frame: Vec<u8>,
    staging: &Path,
    plan: &CapturePlan,
    facts: &ConsoleFacts,
    inputs: &CaptureInputs,
    now: &mut dyn FnMut() -> Result<String, RunnerPs3Error>,
) -> Result<Staged, RunnerPs3Error> {
    let captured_at = now()?;
    blank_identity(&mut frame, &plan.manifest)?;
    std::fs::create_dir_all(staging).map_err(|source| RunnerPs3Error::LocalWrite {
        path: staging.to_path_buf(),
        source,
    })?;
    let staged = staging.join(FRAME_FILE);
    write_local(&staged, &frame)?;
    let observation = frame_to_observation(&staged, &plan.manifest, &facts.firmware)?;
    let record = provenance::build(inputs, &frame, captured_at)?;
    let record_json = serde_json::to_string_pretty(&record)?;
    Ok(Staged {
        frame,
        observation: observation_json(&observation)?,
        record,
        record_json,
    })
}

/// After a failure before the commit: remove the staging directory,
/// then clean the console up unless the title still runs or the plan
/// keeps the package. Returns `error`.
fn abandon<C: ConsoleOps>(
    console: &mut C,
    staging: &Path,
    error: RunnerPs3Error,
    plan: &CapturePlan,
    target: &Target,
    transcript: &mut Transcript,
) -> RunnerPs3Error {
    if staging.exists() {
        if let Err(e) = std::fs::remove_dir_all(staging) {
            transcript.decision(format!("{} remains: {e}", staging.display()));
        }
    }
    if matches!(error, RunnerPs3Error::StillRunning { .. }) {
        // A running title holds the package and the result open; the
        // operator exits it first.
        transcript.decision("no cleanup while the title still runs");
    } else if !plan.keep_deployed {
        if let Err(cleanup) = run::cleanup(console, target, transcript) {
            transcript.decision(format!("after the failure, {cleanup}"));
        }
    }
    error
}

/// Write the staged capture's three files to `plan.out`, then remove
/// the staging directory.
fn commit_capture(
    plan: &CapturePlan,
    staging: &Path,
    staged: &Staged,
) -> Result<(), RunnerPs3Error> {
    std::fs::create_dir_all(&plan.out).map_err(|source| RunnerPs3Error::LocalWrite {
        path: plan.out.clone(),
        source,
    })?;
    write_local(&plan.out.join(FRAME_FILE), &staged.frame)?;
    write_local(
        &plan.out.join(OBSERVATION_FILE),
        staged.observation.as_bytes(),
    )?;
    write_local(
        &plan.out.join(PROVENANCE_FILE),
        staged.record_json.as_bytes(),
    )?;
    std::fs::remove_dir_all(staging).map_err(|source| RunnerPs3Error::LocalWrite {
        path: staging.to_path_buf(),
        source,
    })
}

/// The capture loop on a console whose identity is `facts`: preflight,
/// deploy, start, wait for the result and then for the XMB, fetch, then
/// the frame, observation and provenance written to `plan.out`, cleanup,
/// and the transcript.
///
/// A failure before the frame is in hand still runs cleanup (unless the
/// plan keeps the package, or the title never returned to the XMB) and
/// returns the failure. A cleanup failure
/// after the runner writes the files returns [`RunnerPs3Error::Cleanup`], and
/// the capture stays written.
///
/// # Errors
///
/// [`RunnerPs3Error::Refused`] for an existing `out` without a recapture
/// reason, and any error of the steps above. `may_reclaim` answers the
/// preflight's question under `plan.reclaim`.
pub fn capture<C: ConsoleOps>(
    console: &mut C,
    plan: &CapturePlan,
    facts: &ConsoleFacts,
    sleep: &mut dyn FnMut(Duration),
    now: &mut dyn FnMut() -> Result<String, RunnerPs3Error>,
    may_reclaim: &mut dyn FnMut(&run::Reclaim) -> Result<bool, RunnerPs3Error>,
    transcript: &mut Transcript,
) -> Result<CaptureProvenance, RunnerPs3Error> {
    if plan.out.exists() && plan.recapture_reason.is_none() {
        return Err(RunnerPs3Error::Refused {
            reason: format!("{} already holds a capture", plan.out.display()),
            clear_with: "rerun with --recapture --reason \"<why this replaces it>\"".to_string(),
        });
    }
    let target = plan.target();
    let package = Package::of(&plan.entry, &plan.manifest);
    let inputs = capture_inputs(plan, &package, facts, &target)?;
    deploy::admit(&package)?;
    run::preflight(
        console,
        &target,
        plan.reclaim,
        may_reclaim,
        &plan.clear_with,
        transcript,
    )?;
    let timeout_ms = plan.manifest.ps3.timeout_ms;
    let fetched = deploy::deploy(console, &target, &package, transcript)
        .and_then(|()| {
            run::start_and_wait(
                console,
                &target,
                timeout_ms,
                plan.poll_ms,
                sleep,
                transcript,
            )
        })
        .and_then(|()| run::fetch_result(console, &target, timeout_ms, transcript))
        .and_then(|frame| check_frame(&frame).map(|()| frame));
    // Everything that can still fail runs against a staging directory
    // beside `out`, so a conversion that fails leaves `out` (and a
    // capture a recapture would replace) untouched.
    let staging = staging_dir(&plan.out);
    let staged = match fetched.and_then(|frame| stage(frame, &staging, plan, facts, &inputs, now)) {
        Ok(staged) => staged,
        Err(error) => return Err(abandon(console, &staging, error, plan, &target, transcript)),
    };
    commit_capture(plan, &staging, &staged)?;
    let record = staged.record;
    transcript.decision(format!("captured {}", record.capture_id));
    let cleaned = if plan.keep_deployed {
        transcript.decision("the package stays deployed (--keep-deployed)");
        Ok(())
    } else {
        run::cleanup(console, &target, transcript)
    };
    transcript
        .write(&plan.out)
        .map_err(|source| RunnerPs3Error::LocalWrite {
            path: plan.out.join(hardware_capture::TRANSCRIPT_FILE),
            source,
        })?;
    cleaned.map(|()| record)
}

#[cfg(test)]
#[path = "tests/capture_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/capture_layout_tests.rs"]
mod capture_layout_tests;

#[cfg(test)]
#[path = "tests/capture_shared_inputs_tests.rs"]
mod capture_shared_inputs_tests;

#[cfg(test)]
#[path = "tests/capture_identity_tests.rs"]
mod capture_identity_tests;

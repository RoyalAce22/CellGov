//! Stages firmware in the store and publishes it under the version in the extracted tree.
//!
//! [`StoreLayout::firmware_staging_dir`](crate::store::StoreLayout::firmware_staging_dir)
//! contains the entire tree before commit. The commit has these steps:
//!
//! 1. Remove the old record.
//! 2. Move the old tree to its tombstone path.
//! 3. Move the staged tree to the entry.
//! 4. Write the new record.
//! 5. Remove the old tree.
//!
//! In that order no step makes a record name an absent tree or a tree of
//! another PUP. The result of a commit that does not finish:
//!
//! - After a failure in steps 1 to 3, the old tree and the old record are
//!   where the commit found them. If the host refuses that too,
//!   [`FirmwareInstallError::RestoreFailed`] names the path of the old tree.
//!   The staging tree stays for the next install to remove.
//! - After a failure in step 4, the new tree is in place with no record, so a
//!   retry needs `--force`. The old tree stays at its tombstone path.
//! - After a crash between steps 1 and 4, the version has no record, so the
//!   store does not list it and an uninstall refuses it. The old tree is whole,
//!   at the entry or at its tombstone path. A retry needs `--force` if a tree
//!   is at the entry.
//! - After a crash in step 5, the new version is complete. A part of the old
//!   tree can stay at its tombstone path.
//!
//! The next commit removes a tree at the tombstone path before step 1 only if
//! another tree is at the entry. If not, that tree stays until step 5. Thus a
//! second failure or crash also leaves the old tree or the new one whole.
//!
//! These results are for a crash of the installer. A host crash can reorder
//! directory changes. It can also lose the contents of new files, because the
//! installer does not flush them. Thus a host crash in step 5, or soon after
//! the install, can damage the new tree when the old one is gone.

#![cfg_attr(
    not(feature = "decrypt"),
    allow(
        dead_code,
        unused_imports,
        reason = "the firmware installer is gated; the feature-on build lints these"
    )
)]

use std::path::{Path, PathBuf};

use cellgov_ps3_abi::format::dev_flash::{DEV_FLASH3_MOUNT, FLASH_MOUNT};
use cellgov_ps3_abi::format::pup::ENTRY_ID_UPDATE_FILES;

use super::core_os;
use super::error::{FirmwareInstallError, PackageFailure};
#[cfg(feature = "decrypt")]
use super::manifest_build::build_manifest;
use super::manifest_build::ManifestOmission;
use super::packages::{bare_name, OuterPackages};
use super::prune::is_install_excluded;
use super::set_aside::{OldTreeLeft, SetAside};
use super::version_txt::read_version;
use crate::keys::KeyVault;
use crate::manifest::{self, serialize_manifest, MANIFEST_FILE};
use crate::progress::{FirmwarePhase, ProgressSink};
use crate::store::error::io_err;
use crate::store::layout::{Artifact, ArtifactKind, StoreLayout, VersionKey};
use crate::store::lock::{lock_artifact, lock_firmware_staging};
use crate::store::record::{
    ArtifactRecord, CoreOsRecord, InstallRecord, SourceRecord, INSTALL_RECORD_FORMAT_VERSION,
};
use crate::store::rename::rename_with_retry;
use crate::store::staging::{dir_non_empty, prepare_staging, read_record, run_or_clean};
use crate::{pup, sce, tar};

/// `source.kind` every firmware record carries.
const FIRMWARE_SOURCE_KIND: &str = "pup";

/// The `update_files` payload: the TAR of SCE-wrapped dev_flash
/// packages.
///
/// The extent is bounds-checked here, so an entry whose declared extent
/// leaves the buffer is distinguished from an absent entry.
pub(super) fn update_files_payload<'a>(
    pup_data: &'a [u8],
    pup: &pup::Pup,
) -> Result<&'a [u8], FirmwareInstallError> {
    let entry = pup
        .entries
        .iter()
        .find(|e| e.entry_id == ENTRY_ID_UPDATE_FILES)
        .ok_or(FirmwareInstallError::NoUpdateFiles)?;
    entry
        .payload(pup_data)
        .ok_or(FirmwareInstallError::UpdateFilesOutOfBounds {
            offset: entry.data_offset,
            length: entry.data_length,
            file_len: pup_data.len(),
        })
}

/// What one package of a flash mount contributed to the staged tree.
#[derive(Debug, Clone)]
pub struct PackageSummary {
    /// Package name, without its outer-TAR directory prefix.
    pub package: String,
    /// Files written to the staging tree.
    pub written: usize,
    /// Entries the emulator prune dropped.
    pub pruned: usize,
    /// Entries whose name addressed no file.
    pub skipped: usize,
}

/// What a completed firmware install produced, for the CLI to report.
#[derive(Debug, Clone)]
pub struct FirmwareInstallOutcome {
    /// The version key read from `vsh/etc/version.txt`.
    pub version: String,
    /// The committed entry directory, holding the mount trees.
    pub entry_dir: PathBuf,
    /// The written `firmware.toml`.
    pub manifest_path: PathBuf,
    /// Modules the manifest covers.
    pub manifest_entries: usize,
    /// Modules the manifest could not cover, and why.
    pub omissions: Vec<ManifestOmission>,
    /// What the CoreOS package yielded: the kernel stored beside
    /// `dev_flash/`, or why there is none.
    pub core_os: CoreOsRecord,
    /// Per-package tallies, in extraction order.
    pub packages: Vec<PackageSummary>,
    /// Files the packages extracted into the tree, not counting the
    /// `firmware.toml` written over them.
    pub files: usize,
    /// How many of [`Self::files`] came from the packages of `dev_flash3/`, or
    /// `None` if the PUP carries no package for that mount.
    pub dev_flash3_files: Option<usize>,
    /// The names of the entries of `update_files` that hold no file for an
    /// install, in archive order.
    pub not_installed: Vec<String>,
    /// The names of the entries of `update_files` that the installer does not
    /// know, in archive order. The install did not open them.
    pub unknown_packages: Vec<String>,
    /// The written install record.
    pub record_path: PathBuf,
    /// Whether `--force` replaced an already-installed version.
    pub replaced: bool,
    /// The replaced tree, if the host did not remove all of it. The next
    /// install with `--force` or uninstall of the version removes it.
    pub old_tree_left: Option<OldTreeLeft>,
    /// Number of failed commit rename attempts before success.
    pub rename_retries: u32,
}

/// The record of the firmware entry keyed `version`, when one is
/// installed.
///
/// Records are the store's index: an unrecorded tree under the entry
/// directory is residue and reads as not installed.
///
/// # Errors
///
/// - [`StoreError::StoreKey`](crate::store::StoreError::StoreKey) when
///   `version` is not a store directory name.
/// - [`StoreError::Io`](crate::store::StoreError::Io) for a record that
///   is there and cannot be read.
/// - [`StoreError::RecordParse`](crate::store::StoreError::RecordParse)
///   for a record this build refuses.
/// - [`FirmwareInstallError::RecordMismatch`] for a record under that
///   key that describes something else.
pub fn installed_record(
    output_dir: &Path,
    version: &str,
) -> Result<Option<InstallRecord>, FirmwareInstallError> {
    let artifact = Artifact::Firmware {
        version: VersionKey::new(version)?,
    };
    let record_path = StoreLayout::new(output_dir).record_path(&artifact);
    let Some(existing) = read_record(&record_path)? else {
        return Ok(None);
    };
    if existing.artifact.kind != ArtifactKind::Firmware || existing.artifact.version != version {
        return Err(FirmwareInstallError::RecordMismatch {
            path: record_path,
            version: version.to_string(),
        });
    }
    Ok(Some(existing))
}

/// Hold the entry this version would commit into.
///
/// Records are the store's index, so an installed version is one with a
/// record; a tree with no record is residue this gate refuses on its
/// own terms. Returns whether an installed version is being replaced.
fn check_entry(
    record_path: &Path,
    entry_dir: &Path,
    version: &str,
    pup_sha256: manifest::Sha256,
    force: bool,
) -> Result<bool, FirmwareInstallError> {
    let Some(existing) = read_record(record_path)? else {
        if dir_non_empty(entry_dir)? && !force {
            return Err(FirmwareInstallError::TargetExists {
                path: entry_dir.to_path_buf(),
            });
        }
        return Ok(false);
    };
    if existing.artifact.kind != ArtifactKind::Firmware || existing.artifact.version != version {
        return Err(FirmwareInstallError::RecordMismatch {
            path: record_path.to_path_buf(),
            version: version.to_string(),
        });
    }
    if !force {
        return Err(if existing.source.sha256 == pup_sha256 {
            FirmwareInstallError::VersionInstalled {
                version: version.to_string(),
                pup_sha256,
            }
        } else {
            FirmwareInstallError::VersionInstalledFromAnotherPup {
                version: version.to_string(),
                installed: existing.source.sha256,
                incoming: pup_sha256,
            }
        });
    }
    Ok(true)
}

/// Decrypt and extract every package of a flash mount into `staging_root`.
///
/// Package failures are collected rather than short-circuiting, so the
/// caller can name every one at once.
#[cfg(feature = "decrypt")]
fn extract_packages(
    packages: &OuterPackages<'_>,
    staging_root: &Path,
    keys: &KeyVault,
    progress: &dyn ProgressSink,
) -> ExtractTally {
    let mut tally = ExtractTally::default();
    // A determinate bar renders only while the measured phase is
    // current, so the whole loop is one phase.
    progress.phase(FirmwarePhase::Extracting.code());
    let dev_flash = packages.dev_flash.iter().map(|entry| (*entry, None));
    let dev_flash3 = packages.dev_flash3.iter();
    let dev_flash3 = dev_flash3.map(|entry| (*entry, Some(DEV_FLASH3_MOUNT)));
    for (entry, mount) in dev_flash.chain(dev_flash3) {
        let short = bare_name(&entry.name);
        progress.item_started(short);
        match extract_one(entry, short, mount, staging_root, keys) {
            Ok((summary, errors)) => tally.add(mount.is_some(), summary, errors),
            Err(failure) => tally.failed.push(failure),
        }
        // The inner file sizes are not known until a package is open,
        // so progress is denominated in the packages' payload bytes.
        progress.advanced(entry.data.len() as u64);
        progress.item_finished();
    }
    tally
}

/// Decrypt one package and extract its files into `staging_root`, less the
/// install-excluded ones.
///
/// If `mount` names a mount, a package with a file of another one is a
/// failure that writes nothing.
#[cfg(feature = "decrypt")]
fn extract_one(
    entry: &tar::TarEntry,
    short: &str,
    mount: Option<&'static str>,
    staging_root: &Path,
    keys: &KeyVault,
) -> Result<(PackageSummary, Vec<tar::ExtractError>), PackageFailure> {
    let inner =
        sce::decrypt_package(&entry.data, keys).map_err(|source| PackageFailure::Decrypt {
            package: short.to_string(),
            source,
        })?;
    let packaged_files = tar::parse(&inner).map_err(|source| PackageFailure::InnerTar {
        package: short.to_string(),
        source,
    })?;
    if let Some(mount) = mount {
        let foreign = |name: &str| {
            tar::route_entry_path(name).is_some_and(|path| path.split('/').next() != Some(mount))
        };
        if let Some(file) = packaged_files.iter().find(|file| foreign(&file.name)) {
            return Err(PackageFailure::ForeignFile {
                package: short.to_string(),
                file: file.name.clone(),
                mount,
            });
        }
    }
    let packaged = packaged_files.len();
    let inner_files: Vec<tar::TarEntry> = packaged_files
        .into_iter()
        .filter(|f| !is_install_excluded(&f.name))
        .collect();
    let report = tar::extract_to_disk(&inner_files, staging_root);
    let summary = PackageSummary {
        package: short.to_string(),
        written: report.written,
        pruned: packaged - inner_files.len(),
        skipped: report.skipped,
    };
    Ok((summary, report.errors))
}

/// What the extraction loop produced, before it is held to the
/// nothing-partial rule.
#[derive(Debug, Default)]
struct ExtractTally {
    files: usize,
    /// `None` when the PUP carries no package for `dev_flash3/`.
    dev_flash3_files: Option<usize>,
    packages: Vec<PackageSummary>,
    failed: Vec<PackageFailure>,
    extract_errors: Vec<tar::ExtractError>,
}

impl ExtractTally {
    /// Counts one extracted package. `of_dev_flash3` says that it holds the
    /// files of `dev_flash3/`.
    #[cfg(feature = "decrypt")]
    fn add(
        &mut self,
        of_dev_flash3: bool,
        summary: PackageSummary,
        errors: Vec<tar::ExtractError>,
    ) {
        self.files += summary.written;
        if of_dev_flash3 {
            *self.dev_flash3_files.get_or_insert(0) += summary.written;
        }
        self.packages.push(summary);
        self.extract_errors.extend(errors);
    }

    /// Refuse a run that wrote nothing, or that is short of the
    /// firmware the PUP carries.
    ///
    /// A manifest built over a partial tree would record the gap as if
    /// it were the image. Every later run would then compare against a
    /// firmware set short of the PUP's.
    fn into_complete(self, attempted: usize) -> Result<Self, FirmwareInstallError> {
        if !self.failed.is_empty() || !self.extract_errors.is_empty() {
            return Err(FirmwareInstallError::PartialInstall {
                files: self.files,
                packages: attempted,
                packages_failed: self.failed,
                extract_errors: self.extract_errors,
            });
        }
        if self.files == 0 {
            return Err(FirmwareInstallError::ProducedNothing {
                packages: attempted,
            });
        }
        Ok(self)
    }
}

/// Install one PUP into `output_dir`'s versioned store, at
/// `firmware/<version>/`.
///
/// The version cannot be known before the tree is extracted, so the
/// whole install stages first and the duplicate-version gate runs
/// against the staged tree; `force` replaces an installed version whole.
///
/// # Errors
///
/// [`StoreError::PreStore`](crate::store::StoreError::PreStore) when the
/// root still holds the pre-store layout. Nothing is read or staged
/// before this refusal.
///
/// [`FirmwareInstallError::NoDevFlashPackages`] when the PUP names no
/// firmware tree, [`FirmwareInstallError::PartialInstall`] when any
/// package failed to land, [`FirmwareInstallError::VersionInstalled`] and
/// [`FirmwareInstallError::VersionInstalledFromAnotherPup`] for a
/// duplicate, [`FirmwareInstallError::TargetExists`] for an unrecorded
/// entry directory that is not empty, and the container / staging /
/// record failures.
///
/// [`StoreError::Locked`](crate::store::StoreError::Locked) comes from
/// either of two claims:
///
/// - the staging directory, claimed before the sweep;
/// - the version's own entry, which the install cannot name until it
///   extracts the tree.
///
/// The second claim therefore refuses only after the whole extraction
/// runs, and the pass discards the staged tree with it.
#[cfg(feature = "decrypt")]
pub fn install_pup(
    pup_data: &[u8],
    keys: &KeyVault,
    output_dir: &Path,
    force: bool,
    progress: &dyn ProgressSink,
) -> Result<FirmwareInstallOutcome, FirmwareInstallError> {
    crate::store::pre_store::preflight(output_dir)?;
    progress.phase(FirmwarePhase::Reading.code());
    let pup = pup::parse(pup_data)?;
    let pup_sha256 = manifest::Sha256(manifest::sha256_of(pup_data));

    progress.phase(FirmwarePhase::ValidatingHmac.code());
    pup::validate_hashes(pup_data, &pup, keys)?;

    let update_data = update_files_payload(pup_data, &pup)?;
    let outer_tar = tar::parse(update_data).map_err(FirmwareInstallError::OuterTar)?;
    let packages = OuterPackages::sort(&outer_tar)?;
    let extracted = || packages.dev_flash.iter().chain(&packages.dev_flash3);
    let attempted = extracted().count();
    progress.totals(attempted, extracted().map(|e| e.data.len() as u64).sum());

    let layout = StoreLayout::new(output_dir);
    // The claim precedes the sweep and holds past the commit rename
    // that moves the staging directory onto the entry it becomes.
    let _staging_lock = lock_firmware_staging(&layout)?;
    let staging_root = layout.firmware_staging_dir();
    prepare_staging(
        &staging_root,
        progress,
        FirmwarePhase::ClearingStaging.code(),
    )?;

    let (staged, _version_lock) =
        run_or_clean(&staging_root, FirmwareInstallError::staging_residue, || {
            let tally = extract_packages(&packages, &staging_root, keys, progress)
                .into_complete(attempted)?;

            let dev_flash_dir = staging_root.join(FLASH_MOUNT);
            let version = VersionKey::new(&read_version(&dev_flash_dir)?)?;
            let artifact = Artifact::Firmware {
                version: version.clone(),
            };
            let entry_dir = layout.entry_dir(&artifact);
            let record_path = layout.record_path(&artifact);
            // The install knows the version only here. The claim holds past
            // the commit that fills the entry.
            let version_lock = lock_artifact(&layout, &artifact)?;
            let replaced = check_entry(
                &record_path,
                &entry_dir,
                version.as_str(),
                pup_sha256,
                force,
            )?;

            progress.phase(FirmwarePhase::BuildingManifest.code());
            let (manifest, omissions) = build_manifest(
                pup_sha256,
                pup.image_version,
                &version,
                &dev_flash_dir,
                keys,
            )?;
            let manifest_entries = manifest.files.len();
            let staged_manifest = dev_flash_dir.join(MANIFEST_FILE);
            std::fs::write(&staged_manifest, serialize_manifest(&manifest)?)
                .map_err(io_err("write", &staged_manifest))?;

            // A kernel omission fails nothing; the record names it.
            progress.phase(FirmwarePhase::UnpackingKernel.code());
            let core_os = core_os::unpack(&outer_tar, &staging_root, keys).into_record();

            let staged = Staged {
                record: InstallRecord {
                    format_version: INSTALL_RECORD_FORMAT_VERSION,
                    artifact: ArtifactRecord {
                        kind: artifact.kind(),
                        version: version.as_str().to_string(),
                        store_path: layout.store_path_of(&entry_dir)?,
                    },
                    source: SourceRecord::local(FIRMWARE_SOURCE_KIND, pup_sha256),
                    // A firmware entry's per-file manifest is the
                    // `firmware.toml` inside its tree, so the record carries
                    // no file map.
                    title: None,
                    files: std::collections::BTreeMap::new(),
                    rap: None,
                    core_os: Some(core_os),
                },
                version: version.as_str().to_string(),
                entry_dir,
                record_path,
                manifest_entries,
                omissions,
                files: tally.files,
                dev_flash3_files: tally.dev_flash3_files,
                packages: tally.packages,
                replaced,
            };
            Ok((staged, version_lock))
        })?;

    let committed = commit(&staging_root, &staged, progress)?;
    progress.finished();

    Ok(FirmwareInstallOutcome {
        manifest_path: staged.entry_dir.join(FLASH_MOUNT).join(MANIFEST_FILE),
        version: staged.version,
        entry_dir: staged.entry_dir,
        manifest_entries: staged.manifest_entries,
        omissions: staged.omissions,
        core_os: staged
            .record
            .core_os
            .expect("invariant: the staged record carries the block built above"),
        packages: staged.packages,
        files: staged.files,
        dev_flash3_files: staged.dev_flash3_files,
        not_installed: packages.not_installed,
        unknown_packages: packages.unknown,
        record_path: staged.record_path,
        replaced: staged.replaced,
        old_tree_left: committed.old_tree_left,
        rename_retries: committed.rename_retries,
    })
}

/// The staged install, complete and gated, awaiting its commit rename.
struct Staged {
    record: InstallRecord,
    version: String,
    entry_dir: PathBuf,
    record_path: PathBuf,
    manifest_entries: usize,
    omissions: Vec<ManifestOmission>,
    files: usize,
    dev_flash3_files: Option<usize>,
    packages: Vec<PackageSummary>,
    replaced: bool,
}

/// What a commit that put the staged tree in place tells its caller.
#[derive(Debug)]
struct Committed {
    /// The refusals that the rename of the staged tree outwaited.
    rename_retries: u32,
    /// The replaced tree, if the host did not remove all of it.
    old_tree_left: Option<OldTreeLeft>,
}

/// Puts the staged tree and its record in the place of the old ones.
///
/// The module invariants tell what a commit that does not finish leaves, and
/// which retry clears it.
fn commit(
    staging_root: &Path,
    staged: &Staged,
    progress: &dyn ProgressSink,
) -> Result<Committed, FirmwareInstallError> {
    progress.phase(FirmwarePhase::Committing.code());
    if let Some(parent) = staged.entry_dir.parent() {
        std::fs::create_dir_all(parent).map_err(io_err("create dir", parent))?;
    }
    let text = staged.record.to_toml()?;
    let old = SetAside::take(&staged.entry_dir, &staged.record_path, rename_with_retry)?;
    let rename_retries = match rename_with_retry(staging_root, &staged.entry_dir) {
        Ok(retries) => retries,
        Err(source) => {
            return Err(old.put_back(FirmwareInstallError::CommitFailed {
                staging_root: staging_root.to_path_buf(),
                entry_dir: staged.entry_dir.clone(),
                source,
            }))
        }
    };
    core_os::write_whole(&staged.record_path, text.as_bytes()).map_err(|source| {
        FirmwareInstallError::RecordNotWritten {
            path: staged.record_path.clone(),
            entry_dir: staged.entry_dir.clone(),
            source,
        }
    })?;
    if old.holds_tree() {
        // Removing an installed firmware tree is slow.
        progress.phase(FirmwarePhase::Clearing.code());
    }
    Ok(Committed {
        rename_retries,
        old_tree_left: old.discard(),
    })
}

#[cfg(test)]
#[path = "tests/install_tests.rs"]
mod tests;

#[cfg(all(test, feature = "decrypt"))]
#[path = "tests/dev_flash3_tests.rs"]
mod dev_flash3_tests;

#[cfg(test)]
#[path = "tests/commit_discipline_tests.rs"]
mod commit_discipline_tests;

#[cfg(test)]
#[path = "tests/installed_record_tests.rs"]
mod installed_record_tests;

#[cfg(test)]
#[path = "tests/staging_residue_tests.rs"]
mod staging_residue_tests;

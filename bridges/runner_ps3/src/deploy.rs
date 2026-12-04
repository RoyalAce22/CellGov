//! Deployment of a packaged microtest to the console: the EBOOT, its
//! PARAM.SFO and the siblings the manifest declares, under the game
//! directory of the manifest's appid.
//!
//! The package is what `tests/micro/support/common/package_ps3.sh` leaves in
//! `build/ps3/`. The siblings go into `USRDIR` beside the EBOOT. The
//! started program has no `/app_home`, even when webMAN mounts the game
//! directory first, so it reads them by their `/dev_hdd0/game` path.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use cellgov_observation::manifest::ConsoleManifest;
use cellgov_observation::micro_suite::{family_cases, EntryKind, SuiteEntry, MANIFEST_FILE};
use cellgov_ps3_abi::format::elf::{ELFCLASS64, ELF_EI_CLASS, ELF_MAGIC};
use cellgov_ps3_abi::format::sce::SCE_MAGIC;

use crate::error::RunnerPs3Error;
use crate::passive;
use crate::run::{ConsoleOps, Target};
use crate::transcript::Transcript;

/// The packaged EBOOT's file name.
pub const EBOOT: &str = "EBOOT.BIN";
/// The package's parameter file name.
pub const PARAM_SFO: &str = "PARAM.SFO";

/// The files of one packaged microtest, on this machine. The build
/// directory is the entry's: `build/`, or `build/<case ID>/` for a
/// family case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The manifest's test name, which is the case ID for a family case.
    pub test: String,
    /// The microtest directory, the manifest's.
    pub test_dir: PathBuf,
    /// `<build>/ps3/EBOOT.BIN`.
    pub eboot: PathBuf,
    /// `<build>/ps3/PARAM.SFO`.
    pub param_sfo: PathBuf,
    /// `<build>/ps3/<name>.elf`, the relink the EBOOT wraps.
    pub ps3_elf: PathBuf,
    /// `<build>/<name>.elf`, the reference the emulators run.
    pub reference_elf: PathBuf,
    /// Each `[ps3] files` entry, by name, under `<build>/ps3/`.
    pub siblings: Vec<(String, PathBuf)>,
}

impl Package {
    /// The package of the suite entry `entry`, whose manifest the runner
    /// reads as `manifest`.
    pub fn of(entry: &SuiteEntry, manifest: &ConsoleManifest) -> Self {
        let test_dir = entry.dir.clone();
        let build = entry.build_dir();
        let ps3 = build.join("ps3");
        let name = &manifest.test.name;
        Self {
            test: name.clone(),
            eboot: ps3.join(EBOOT),
            param_sfo: ps3.join(PARAM_SFO),
            ps3_elf: ps3.join(format!("{name}.elf")),
            reference_elf: build.join(format!("{name}.elf")),
            siblings: manifest
                .ps3
                .files
                .iter()
                .map(|file| (file.clone(), ps3.join(file)))
                .collect(),
            test_dir,
        }
    }
}

/// The suite entry of the microtest whose manifest `manifest` sits at
/// `manifest_path`. The entry has the manifest's test name as its ID.
/// A relative `manifest_path` resolves against the current directory, and
/// the entry's directory is absolute.
///
/// # Errors
///
/// - [`RunnerPs3Error::Usage`] when the file is not named
///   [`MANIFEST_FILE`].
/// - [`RunnerPs3Error::Usage`] when the manifest declares a family. The
///   runner deploys the cases of a family one at a time by `--case`.
/// - [`RunnerPs3Error::Suite`] when the family's table does not read.
/// - [`RunnerPs3Error::LocalRead`] when the current directory does not
///   read.
pub fn manifest_entry(
    manifest_path: &Path,
    manifest: &ConsoleManifest,
) -> Result<SuiteEntry, RunnerPs3Error> {
    let base = std::env::current_dir().map_err(|source| RunnerPs3Error::LocalRead {
        path: manifest_path.to_path_buf(),
        source,
    })?;
    manifest_entry_from(manifest_path, &base, manifest)
}

/// [`manifest_entry`] with a relative `manifest_path` resolved against
/// `base`.
fn manifest_entry_from(
    manifest_path: &Path,
    base: &Path,
    manifest: &ConsoleManifest,
) -> Result<SuiteEntry, RunnerPs3Error> {
    // The entry reads its manifest, family table and provenance hash from
    // `<dir>/manifest.toml`, so any other file name would run under one
    // manifest and record another.
    if manifest_path.file_name() != Some(OsStr::new(MANIFEST_FILE)) {
        return Err(RunnerPs3Error::Usage(format!(
            "{} is not a microtest manifest: name the {MANIFEST_FILE} in the microtest directory",
            manifest_path.display()
        )));
    }
    // The parent of a bare `manifest.toml` is empty, and that of
    // `./manifest.toml` is `.`. Neither has the directory name that the
    // family check reads, so the parent comes from the absolute path.
    let resolved = std::path::absolute(base.join(manifest_path)).map_err(|source| {
        RunnerPs3Error::LocalRead {
            path: manifest_path.to_path_buf(),
            source,
        }
    })?;
    let dir = resolved
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf);
    if let Some(cases) = family_cases(&dir)? {
        let first = cases.first().map_or("<case ID>", |case| case.id.as_str());
        return Err(RunnerPs3Error::Usage(format!(
            "{} declares a family of {} cases; name one with --case, such as --case {first}",
            manifest_path.display(),
            cases.len()
        )));
    }
    Ok(SuiteEntry {
        id: manifest.test.name.clone(),
        dir,
        kind: EntryKind::Microtest,
        row: None,
    })
}

fn read(path: &Path) -> Result<Vec<u8>, RunnerPs3Error> {
    std::fs::read(path).map_err(|source| RunnerPs3Error::LocalRead {
        path: path.to_path_buf(),
        source,
    })
}

/// Refuse a package whose PPU code holds a passive-only syscall number:
/// the relink, and every sibling that is a PPU program. The verbs that
/// deploy call this before anything reaches the console, ahead of the
/// stale-result and reclaim steps.
///
/// A sibling is a PPU program when it is a big-endian ELF64, or a SELF.
/// The scan cannot read a SELF, so it reads the plain ELF that
/// `package_ps3.sh` copies beside it under the same stem. An ELF32
/// sibling is an SPU image, which sends no syscall, and any other
/// sibling is data.
///
/// # Errors
///
/// [`RunnerPs3Error::LocalRead`] when the relink or a sibling cannot be
/// read, [`RunnerPs3Error::SelfWithoutElf`] when a SELF sibling has no
/// plain ELF beside it, and [`RunnerPs3Error::PassiveOnlySyscall`] and
/// [`RunnerPs3Error::UnscannableElf`] from the [`passive`] scan.
pub fn admit(package: &Package) -> Result<(), RunnerPs3Error> {
    scan(&package.ps3_elf)?;
    for (_, path) in &package.siblings {
        let bytes = read(path)?;
        if bytes.starts_with(&SCE_MAGIC) {
            let elf = path.with_extension("elf");
            if !elf.is_file() {
                return Err(RunnerPs3Error::SelfWithoutElf {
                    sibling: path.clone(),
                    elf,
                });
            }
            scan(&elf)?;
        } else if bytes.starts_with(&ELF_MAGIC) && bytes.get(ELF_EI_CLASS) == Some(&ELFCLASS64) {
            scan(path)?;
        }
    }
    Ok(())
}

/// Refuse the PPU program at `path` if it holds a passive-only syscall
/// number.
fn scan(path: &Path) -> Result<(), RunnerPs3Error> {
    let elf = read(path)?;
    match passive::first_passive_only_load(&elf, path)? {
        Some((number, offset)) => Err(RunnerPs3Error::PassiveOnlySyscall {
            elf: path.to_path_buf(),
            number,
            offset,
        }),
        None => Ok(()),
    }
}

/// Create the game directory and `USRDIR`, then store these files:
///
/// - the PARAM.SFO in the game directory;
/// - the EBOOT and every sibling in `USRDIR`;
/// - last, the [`crate::run::DEPLOYED_TEST_FILE`] that names the package's test, which
///   `run` and `fetch` check.
///
/// Every local file is read, and the PPU relink scanned for a
/// passive-only syscall, before anything is sent. A missing build output
/// or a refused probe therefore changes nothing on the console.
///
/// # Errors
///
/// [`RunnerPs3Error::LocalRead`] naming the first package file the
/// runner cannot read, [`RunnerPs3Error::PassiveOnlySyscall`] and
/// [`RunnerPs3Error::UnscannableElf`] from the
/// [`passive`] scan, and [`RunnerPs3Error::Transport`]
/// for a failed exchange.
pub fn deploy<C: ConsoleOps>(
    console: &mut C,
    target: &Target,
    package: &Package,
    transcript: &mut Transcript,
) -> Result<(), RunnerPs3Error> {
    admit(package)?;
    let mut usrdir_files = vec![(EBOOT.to_string(), read(&package.eboot)?)];
    for (name, path) in &package.siblings {
        usrdir_files.push((name.clone(), read(path)?));
    }
    let param_sfo = read(&package.param_sfo)?;
    console.make_dir(&target.game_dir, transcript)?;
    console.make_dir(&target.usrdir, transcript)?;
    console.store(
        &format!("{}/{PARAM_SFO}", target.game_dir),
        &param_sfo,
        transcript,
    )?;
    for (name, bytes) in &usrdir_files {
        console.store(&format!("{}/{name}", target.usrdir), bytes, transcript)?;
    }
    console.store(
        &target.deployed_test_path(),
        package.test.as_bytes(),
        transcript,
    )?;
    transcript.decision(format!(
        "deployed {} file(s) under {}",
        usrdir_files.len() + 2,
        target.game_dir
    ));
    Ok(())
}

#[cfg(test)]
#[path = "tests/deploy_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/deploy_manifest_entry_tests.rs"]
mod manifest_entry_tests;

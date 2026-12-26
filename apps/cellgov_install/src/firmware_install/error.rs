//! The failure type for a firmware install.

use std::path::{Path, PathBuf};

use cellgov_ps3_abi::format::pup::ENTRY_ID_UPDATE_FILES;

use crate::manifest::{ManifestError, Sha256 as HexSha256};
use crate::sce::SceError;
use crate::store::rename::RenameRefused;
use crate::tar::{ExtractError, TarParseError};

/// Why one package of a flash mount produced no files.
#[derive(Debug, thiserror::Error)]
pub enum PackageFailure {
    /// The SCE envelope did not open under any package keyset.
    #[error("{package}: {source}")]
    Decrypt {
        /// Outer-TAR name of the package.
        package: String,
        /// Why the decrypt failed.
        #[source]
        source: SceError,
    },
    /// The decrypted payload is not the TAR the package should carry.
    #[error("{package}: inner TAR parse: {source}")]
    InnerTar {
        /// Outer-TAR name of the package.
        package: String,
        /// Why the payload would not parse.
        #[source]
        source: TarParseError,
    },
    /// The package of one mount holds a file of another mount.
    #[error("{package}: {file} is not a file of {mount}")]
    ForeignFile {
        /// Outer-TAR name of the package.
        package: String,
        /// The path of the file in the package.
        file: String,
        /// The mount of the package.
        mount: &'static str,
    },
}

/// Why a firmware install failed.
#[derive(Debug, thiserror::Error)]
pub enum FirmwareInstallError {
    /// PUP parsing or HMAC validation failed.
    #[error("PUP: {0}")]
    Pup(#[from] crate::pup::PupError),
    /// The PUP carries no `update_files` entry, so it holds no
    /// firmware payload.
    #[error("PUP has no entry 0x{ENTRY_ID_UPDATE_FILES:x} (update_files)")]
    NoUpdateFiles,
    /// The extent of the `update_files` entry exceeds the PUP buffer.
    #[error(
        "PUP entry 0x{ENTRY_ID_UPDATE_FILES:x} (update_files) spans \
         0x{offset:x}..+0x{length:x}, past the 0x{file_len:x}-byte file"
    )]
    UpdateFilesOutOfBounds {
        /// `data_offset` the entry declared.
        offset: u64,
        /// `data_length` the entry declared.
        length: u64,
        /// Length of the PUP buffer the extent was measured against.
        file_len: usize,
    },
    /// The `update_files` payload is not a parseable TAR.
    #[error("PUP update_files TAR: {0}")]
    OuterTar(#[source] TarParseError),
    /// The `update_files` TAR carries no dev_flash payload package, so
    /// there is no firmware tree to extract.
    #[error("PUP update_files carries no dev_flash_* package")]
    NoDevFlashPackages,
    /// Extraction wrote no files from the packages of the flash mounts.
    #[error("install produced 0 files from {packages} flash package(s)")]
    ProducedNothing {
        /// Number of packages of a flash mount that the outer TAR carried.
        packages: usize,
    },
    /// A package would not decrypt, or an entry would not be written,
    /// so the staged tree is short of the firmware the PUP carries.
    #[error(
        "partial install: {files} file(s) staged, {} of {packages} package(s) failed, \
         {} entry write(s) failed",
        packages_failed.len(), extract_errors.len()
    )]
    PartialInstall {
        /// Files that did land in the staging tree.
        files: usize,
        /// Number of packages of a flash mount that the install attempted.
        packages: usize,
        /// The packages that produced nothing, in encounter order.
        packages_failed: Vec<PackageFailure>,
        /// Per-entry write failures, in encounter order.
        extract_errors: Vec<ExtractError>,
    },
    /// `vsh/etc/version.txt` is absent from the extracted tree or could
    /// not be read, so nothing names the entry the install commits to.
    #[error("read {}: {source}", path.display())]
    VersionUnreadable {
        /// Where the version file was expected.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: std::io::Error,
    },
    /// The first line of `version.txt` lacks a usable `release` record.
    #[error(
        "{} opens with {leading:?}, which is not a release:<MM>.<mmmm>: or \
         release:<MM>.<mm>: record",
        path.display()
    )]
    VersionUnparseable {
        /// The file that was read.
        path: PathBuf,
        /// The file's first line, cut to a bounded length.
        leading: String,
    },
    /// That firmware version is installed, from this same PUP.
    #[error(
        "firmware {version} is already installed, from this same PUP (sha256 {}); \
         pass --force to reinstall it",
        pup_sha256.to_hex()
    )]
    VersionInstalled {
        /// The version key that is already taken.
        version: String,
        /// The source hash both installs share.
        pup_sha256: HexSha256,
    },
    /// That firmware version is installed, from a different PUP.
    #[error(
        "firmware {version} is already installed, from PUP sha256 {}, and this PUP is {}; \
         pass --force to replace it",
        installed.to_hex(), incoming.to_hex()
    )]
    VersionInstalledFromAnotherPup {
        /// The version key that is already taken.
        version: String,
        /// Source hash the installed entry came from.
        installed: HexSha256,
        /// Source hash of the PUP being installed.
        incoming: HexSha256,
    },
    /// The entry directory holds an unrecorded tree, so the store
    /// cannot say what is in it.
    #[error("install target {} already exists; pass --force to overwrite", path.display())]
    TargetExists {
        /// The non-empty entry directory.
        path: PathBuf,
    },
    /// The version the PUP names has no record, so there is no entry to
    /// complete.
    #[error(
        "firmware {version} is not installed, so there is no entry to complete; install it \
         with `cellgov firmware install <PS3UPDAT.PUP>`"
    )]
    NotInstalled {
        /// The version the PUP's `version.txt` names.
        version: String,
    },
    /// The installed entry came from a different PUP, so this one cannot
    /// complete it in place.
    #[error(
        "firmware {version} was installed from PUP sha256 {}, and this PUP is {}; completing \
         an entry in place takes the PUP it was installed from, or reinstall with --force",
        installed.to_hex(), incoming.to_hex()
    )]
    CompletionPupMismatch {
        /// The installed version.
        version: String,
        /// Source hash the installed entry came from.
        installed: HexSha256,
        /// Source hash of the PUP offered.
        incoming: HexSha256,
    },
    /// The record names a tree that is not there, so there is nothing
    /// to write the kernel beside.
    #[error(
        "firmware {version} is recorded, but its entry {} holds no tree; reinstall it with \
         `cellgov firmware install <PS3UPDAT.PUP> --force`",
        path.display()
    )]
    EntryTreeAbsent {
        /// The installed version.
        version: String,
        /// The entry directory the record names.
        path: PathBuf,
    },
    /// The record's `store_path` names a tree that is not this
    /// version's entry, so a kernel written there would land in an
    /// entry another record owns.
    #[error(
        "install record for firmware {version:?} names the tree {store_path:?}, which is not \
         this version's entry"
    )]
    RecordTreeForeign {
        /// The installed version.
        version: String,
        /// The `store_path` the record declared.
        store_path: String,
    },
    /// A record naming this firmware entry describes something else.
    #[error(
        "install record {} does not describe firmware {version:?}",
        path.display()
    )]
    RecordMismatch {
        /// The offending record.
        path: PathBuf,
        /// The version being installed.
        version: String,
    },
    /// Building or serialising `firmware.toml` failed.
    #[error("{0}")]
    Manifest(#[from] ManifestError),
    /// Decrypting an installed module to hash it for the manifest
    /// failed for a reason other than a missing key.
    #[error("read {}: {source}", path.display())]
    ModuleReadFailed {
        /// The module that could not be read.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: std::io::Error,
    },
    /// A module's path under the firmware tree is not valid UTF-8, so
    /// `firmware.toml` cannot name it.
    #[error("non-utf8 firmware path: {}", path.display())]
    NonUtf8Path {
        /// The offending path.
        path: PathBuf,
    },
    /// The host did not move the installed tree out of the way. The old
    /// tree and its record stay, unless this is the cause of a
    /// [`Self::RestoreFailed`].
    #[error(
        "move the installed tree {} out of the way: {source}; close the programs that use it \
         and retry",
        entry_dir.display()
    )]
    ReplaceRefused {
        /// The installed entry.
        entry_dir: PathBuf,
        /// The refusal and its attempt count.
        #[source]
        source: RenameRefused,
    },
    /// The install failed with `cause`, and the host then did not put the
    /// old tree or its record back.
    #[error(
        "{cause}; the old installation is not back in place: {source}{}",
        render_old_tree(tree.as_deref())
    )]
    RestoreFailed {
        /// Where the old tree is now, or `None` if the old record named an
        /// absent tree.
        tree: Option<PathBuf>,
        /// Why the host did not put the tree or the record back.
        #[source]
        source: std::io::Error,
        /// The first failure.
        cause: Box<FirmwareInstallError>,
    },
    /// The host did not move the staged tree to its entry. An old tree and
    /// its record are where the install found them, unless this is the cause
    /// of a [`Self::RestoreFailed`].
    #[error(
        "commit {} -> {}: {source}; the extracted tree is left at {} and the next install \
         sweeps it, so retrying is safe",
        staging_root.display(), entry_dir.display(), staging_root.display()
    )]
    CommitFailed {
        /// The staged tree still on disk.
        staging_root: PathBuf,
        /// The entry it was to become.
        entry_dir: PathBuf,
        /// The refusal and its attempt count.
        #[source]
        source: RenameRefused,
    },
    /// The new tree is at its entry, and the host did not write its record.
    /// A replaced tree stays at its tombstone path.
    #[error(
        "write {}: {source}; the new tree is in place at {} with no record, so a retry needs \
         --force",
        path.display(), entry_dir.display()
    )]
    RecordNotWritten {
        /// The record that is absent.
        path: PathBuf,
        /// The entry with the new tree.
        entry_dir: PathBuf,
        /// Why the host did not write the record.
        #[source]
        source: std::io::Error,
    },
    /// A store-layer failure: the root, the lock, the key, the record
    /// or a filesystem operation.
    #[error(transparent)]
    Store(#[from] crate::store::StoreError),
    /// A pre-commit fault was followed by a cleanup that could not
    /// discard the staging root, so residue outlived the failed install.
    #[error("{cause}; the staging root {} could not be discarded: {source}", path.display())]
    StagingResidue {
        /// The staging root still on disk.
        path: PathBuf,
        /// Why the cleanup removal failed.
        #[source]
        source: std::io::Error,
        /// The pre-commit fault that triggered the cleanup.
        cause: Box<FirmwareInstallError>,
    },
}

fn render_old_tree(tree: Option<&Path>) -> String {
    match tree {
        Some(tree) => format!(
            "; its tree is {}, and a retry keeps it until the new tree is in place",
            tree.display()
        ),
        None => "; it had a record and no tree".to_string(),
    }
}

crate::store::error::from_store_sources!(FirmwareInstallError:
    crate::store::pre_store::PreStoreError,
    crate::store::lock::StoreLockError,
    crate::store::layout::StoreKeyError,
    crate::store::layout::StorePathError,
    toml::ser::Error,
);

impl FirmwareInstallError {
    /// The [`Self::StagingResidue`] for a pre-commit `cause` whose
    /// cleanup could not remove the staging root `path`.
    #[cfg_attr(
        not(feature = "decrypt"),
        allow(dead_code, reason = "only the gated installers stage a tree")
    )]
    pub(crate) fn staging_residue(path: PathBuf, source: std::io::Error, cause: Self) -> Self {
        Self::StagingResidue {
            path,
            source,
            cause: Box::new(cause),
        }
    }
}

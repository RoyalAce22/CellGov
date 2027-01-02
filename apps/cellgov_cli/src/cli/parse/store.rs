//! `cellgov firmware`, `cellgov title`, `cellgov keys`, `cellgov self`.

use std::path::PathBuf;

use super::globals::{GlobalsRead, ReadsGlobals};
use crate::cli::self_load::SCE_INPUT_USAGE_NOTE;

/// `--output`, the store root the installers write under.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct VfsOutput {
    /// Store root (default: the directory enclosing the PS3 VFS root).
    #[arg(long, value_name = "DIR", conflicts_with = "vfs_root")]
    pub output: Option<PathBuf>,
}

/// Which of the shared statuses a `verify` command gives, and for what.
const VERIFY_EXIT_CODES: &str = "Exit codes:
  0   every recorded artefact matched
  4   the tree diverged from what its record holds";

/// `cellgov firmware ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum FirmwareCommand {
    /// Install system software from a PS3UPDAT.PUP.
    #[cfg_attr(
        feature = "decrypt",
        command(after_help = FIRMWARE_INSTALL_EXIT_CODES)
    )]
    Install(FirmwareInstallArgs),
    /// Name every installed firmware version.
    List,
    /// Report one installed version in full.
    Show {
        /// Version key of a `firmware/<key>/` entry.
        #[arg(id = "fw_version", value_name = "VERSION")]
        version: String,
    },
    /// Re-hash an installed version against its manifest and record.
    #[command(after_help = VERIFY_EXIT_CODES)]
    Verify {
        /// Version key of a `firmware/<key>/` entry.
        #[arg(id = "fw_version", value_name = "VERSION")]
        version: String,
    },
    /// Verify a directory of PUP files against the LV2 archive.
    #[command(after_help = PUP_VERIFY_EXIT_CODES)]
    VerifyPups {
        /// Directory that holds the PUP files.
        #[arg(value_name = "DIR")]
        pup_directory: PathBuf,
    },
    /// Refresh the operator-local LV2 kernel coverage report under
    /// `<store>/.cellgov/firmware-kernel-coverage.json`.
    #[command(after_help = KERNELS_EXIT_CODES)]
    Kernels,
    /// Remove an installed firmware version.
    Uninstall(FirmwareUninstallArgs),
}

impl ReadsGlobals for FirmwareCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Install(args) => args.globals_read(),
            Self::List
            | Self::Show { .. }
            | Self::Verify { .. }
            | Self::VerifyPups { .. }
            | Self::Kernels => GlobalsRead {
                vfs_root: true,
                format: true,
                quiet: false,
                verbose: false,
                force_ansi: false,
            },
            Self::Uninstall(args) => args.globals_read(),
        }
    }
}

/// The status `firmware kernels` gives beyond the shared 0-5 contract.
/// A missing key is the normal state of a version and earns no status.
const KERNELS_EXIT_CODES: &str = "Exit codes particular to this command:
  41  a stored kernel yielded no ELF for a reason other than a missing key";

const PUP_VERIFY_EXIT_CODES: &str = "Exit codes:
  0   every archive PUP and every installed tree whose PUP hash names an archive row matched
  4   a PUP was missing or mismatched, or one of those installed trees diverged";

#[cfg(feature = "decrypt")]
const FIRMWARE_INSTALL_EXIT_CODES: &str = "Exit codes particular to this command:
  42  --kernel-only completed, but the PUP yielded no stored kernel";

/// `cellgov firmware install`
#[derive(Debug, clap::Args)]
pub(crate) struct FirmwareInstallArgs {
    /// The PS3UPDAT.PUP to install.
    #[arg(value_name = "PATH")]
    pub path: PathBuf,
    /// Replace the version that is already installed.
    #[arg(long, conflicts_with = "kernel_only")]
    pub force: bool,
    /// Add only the LV2 kernel and lv1.self to the entry this PUP
    /// already installed; its dev_flash tree stays as it is.
    #[arg(long)]
    pub kernel_only: bool,
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for FirmwareInstallArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: true,
            verbose: true,
            force_ansi: true,
        }
    }
}

/// `cellgov firmware uninstall`
#[derive(Debug, clap::Args)]
pub(crate) struct FirmwareUninstallArgs {
    /// Version key of a `firmware/<key>/` entry.
    #[arg(id = "fw_version", value_name = "VERSION")]
    pub version: String,
    /// Re-hash the installed tree against its manifest and record
    /// first.
    #[arg(long)]
    pub verify: bool,
    /// Remove it even though a committed anchor names it, or though
    /// `--verify` found the tree diverged.
    #[arg(long)]
    pub force: bool,
    /// Print the removal plan and stop.
    #[arg(long)]
    pub dry_run: bool,
}

impl ReadsGlobals for FirmwareUninstallArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov title ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum TitleCommand {
    /// Install a base title from a PKG or a decrypted disc image.
    Install(TitleInstallArgs),
    /// Install a GD/HG update PKG over an installed base.
    InstallUpdate(InstallContainerArgs),
    /// Name every installed title, its base, and its updates.
    List,
    /// Report one installed title in full.
    Show {
        /// Title id of a store entry.
        #[arg(value_name = "TITLE_ID")]
        title_id: String,
    },
    /// Re-hash an installed title against its records.
    #[command(after_help = VERIFY_EXIT_CODES)]
    Verify {
        /// Title id of a store entry.
        #[arg(value_name = "TITLE_ID")]
        title_id: String,
        /// Check this version alone: `base`, or an update version key.
        #[arg(long, value_name = "V")]
        ver: Option<String>,
    },
    /// Remove an installed title, or one of its versions.
    Uninstall(UninstallArgs),
}

impl ReadsGlobals for TitleCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Install(args) => args.globals_read(),
            Self::InstallUpdate(args) => args.globals_read(),
            Self::List | Self::Show { .. } | Self::Verify { .. } => GlobalsRead {
                vfs_root: true,
                format: true,
                quiet: false,
                verbose: false,
                force_ansi: false,
            },
            Self::Uninstall(args) => args.globals_read(),
        }
    }
}

/// A container path plus the flags every installer shares.
#[derive(Debug, clap::Args)]
pub(crate) struct InstallContainerArgs {
    /// The container to install.
    #[arg(value_name = "PATH")]
    pub path: PathBuf,
    /// Replace what is already installed there.
    #[arg(long)]
    pub force: bool,
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for InstallContainerArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: true,
            verbose: false,
            force_ansi: true,
        }
    }
}

/// `cellgov title install`
#[derive(Debug, clap::Args)]
pub(crate) struct TitleInstallArgs {
    /// A PKG or a decrypted ISO; the container kind is read from the
    /// file.
    #[arg(value_name = "PKG|ISO")]
    pub path: PathBuf,
    /// RAP for a license-1/2 NPDRM title.
    #[arg(long, value_name = "PATH")]
    pub rap: Option<PathBuf>,
    /// Replace an existing install of this title.
    #[arg(long)]
    pub force: bool,
    /// Leave the system software a disc image ships uninstalled and
    /// unrecorded, instead of registering it as the firmware entry the
    /// title was certified against.
    #[arg(long)]
    pub no_firmware: bool,
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for TitleInstallArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: true,
            verbose: false,
            force_ansi: true,
        }
    }
}

/// `cellgov title uninstall`
///
/// Without a scope flag the title id names its base alone, which is
/// refused while updates are installed.
#[derive(Debug, clap::Args)]
pub(crate) struct UninstallArgs {
    /// Title id to remove.
    #[arg(value_name = "TITLE_ID")]
    pub title_id: String,
    /// Remove one version alone: `base`, or an update version key.
    #[arg(long, value_name = "V", conflicts_with_all = ["updates", "all"])]
    pub ver: Option<String>,
    /// Remove every installed update, keeping the base.
    #[arg(long, conflicts_with = "all")]
    pub updates: bool,
    /// Remove every update and the base.
    #[arg(long)]
    pub all: bool,
    /// Re-hash the live tree against the install record first.
    #[arg(long)]
    pub verify: bool,
    /// Leave the RAP in exdata; another title may share it.
    #[arg(long)]
    pub keep_rap: bool,
    /// Remove even when `--verify` finds a modified tree.
    #[arg(long)]
    pub force: bool,
    /// Print the removal plan and stop.
    #[arg(long)]
    pub dry_run: bool,
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for UninstallArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

impl UninstallArgs {
    /// Resolves the uninstall scope, with the base as the default.
    ///
    /// If callers set conflicting scope flags directly, the command exits with a usage error.
    pub(crate) fn scope(&self) -> cellgov_install::game_uninstall::UninstallScope {
        use cellgov_install::game_uninstall::UninstallScope;
        match (&self.ver, self.updates, self.all) {
            (Some(v), false, false) if v == cellgov_boot::manifest::BASE_GAME_VER => {
                UninstallScope::Base
            }
            (Some(v), false, false) => UninstallScope::Update(v.clone()),
            (None, true, false) => UninstallScope::Updates,
            (None, false, true) => UninstallScope::All,
            (None, false, false) => UninstallScope::Base,
            _ => super::die_usage(
                "--ver, --updates and --all each name a different scope; pass one of them",
            ),
        }
    }
}

/// The outcomes `keys show` has beyond the shared 0-5 contract.
const KEYS_SHOW_EXIT_CODES: &str = "Exit codes particular to this command:
  40  the vault loaded, but a decrypt path would find a key missing";

/// `cellgov keys ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum KeysCommand {
    /// Inventory of the vault a decrypt would read.
    #[command(after_help = KEYS_SHOW_EXIT_CODES)]
    Show {
        /// Read this vault instead of the configured one.
        #[arg(value_name = "PATH")]
        path: Option<PathBuf>,
        #[command(flatten)]
        output: VfsOutput,
    },
    /// Normalize a keys file or directory into the store's vault.
    Import(KeysPathArgs),
    /// Delete the store's vault.
    Remove {
        #[command(flatten)]
        output: VfsOutput,
    },
}

impl ReadsGlobals for KeysCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Show { .. } | Self::Remove { .. } => GlobalsRead {
                vfs_root: true,
                format: false,
                quiet: false,
                verbose: false,
                force_ansi: false,
            },
            Self::Import(args) => args.globals_read(),
        }
    }
}

/// `cellgov keys import`
#[derive(Debug, clap::Args)]
pub(crate) struct KeysPathArgs {
    /// Keys file or directory to read.
    #[arg(value_name = "PATH")]
    pub path: PathBuf,
    /// Drop the vault already installed instead of merging into it.
    #[arg(long)]
    pub replace: bool,
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for KeysPathArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov self ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum SelfCommand {
    /// Write a SELF's plaintext ELF to a file.
    Decrypt(SelfDecryptArgs),
}

impl ReadsGlobals for SelfCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Decrypt(args) => args.globals_read(),
        }
    }
}

/// `cellgov self decrypt`
#[derive(Debug, clap::Args)]
#[command(after_help = SCE_INPUT_USAGE_NOTE)]
pub(crate) struct SelfDecryptArgs {
    /// The SELF to decrypt.
    #[arg(value_name = "SELF")]
    pub self_path: PathBuf,
    /// Where to write the plaintext ELF (default: alongside the input).
    #[arg(long, value_name = "PATH")]
    pub output: Option<PathBuf>,
    /// Use this RAP instead of the one under the VFS root.
    #[arg(long, value_name = "PATH")]
    pub rap: Option<PathBuf>,
}

impl ReadsGlobals for SelfDecryptArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

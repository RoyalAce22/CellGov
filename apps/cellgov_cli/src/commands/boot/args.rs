//! The flag groups of the commands that boot a title, in `boot`, `explore`
//! and `dev`.

use std::path::{Path, PathBuf};

use crate::boot_log::{GuestLog, Level, Subject};
use crate::cli::parse::value;
use cellgov_compare::{BootOverrides, ConsoleIdentityOverride};

/// `boot bench --all` joins this group to exclude single-title selectors.
pub(super) const TITLE_SELECTOR_GROUP: &str = "title_selector";

/// Which installed title the boot runs.
#[derive(Debug, Clone, clap::Args)]
#[group(id = TITLE_SELECTOR_GROUP, required = true, multiple = false)]
pub(crate) struct TitleSelector {
    /// Short name from the title registry.
    #[arg(long, value_name = "NAME")]
    pub title: Option<String>,
    /// Content id (serial) from the title registry.
    #[arg(long, value_name = "ID")]
    pub content_id: Option<String>,
    /// A title manifest outside the registry.
    #[arg(long, value_name = "PATH")]
    pub title_manifest: Option<PathBuf>,
}

/// Which firmware and which content version the store composes.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct BootSelection {
    /// Installed firmware version. Without it, a disc title boots the
    /// firmware its record says it shipped with. Any other title, or a
    /// disc whose record names none, boots the only installed firmware.
    /// With none or several installed, the store refuses.
    #[arg(long, value_name = "VERSION")]
    pub fw: Option<String>,
    /// Installed content version; may be omitted when exactly one is a
    /// candidate.
    #[arg(long, value_name = "base|VERSION")]
    pub game_ver: Option<String>,
    /// A `sys/external` tree outside the store. Marks the run
    /// unmanaged, so it carries no firmware version.
    #[arg(long, value_name = "DIR", conflicts_with = "fw")]
    pub firmware_dir: Option<PathBuf>,
}

/// Clap carries this heading past the flattened [`BootOverrideArgs`].
/// Later arguments need an explicit heading.
pub(super) const BOOT_OVERRIDE_HEADING: &str =
    "Boot overrides (the anchor gates no run that sets one)";

/// The flags that set a run's [`BootOverrides`].
#[derive(Debug, Clone, Default, clap::Args)]
#[command(next_help_heading = BOOT_OVERRIDE_HEADING)]
pub(crate) struct BootOverrideArgs {
    /// Run no firmware module's module_start in the boot process.
    #[arg(long)]
    pub skip_module_start: bool,
    /// Serve the system-class bdj.self program authority id instead of
    /// the one the title's SELF names.
    #[arg(long)]
    pub force_system_authid: bool,
    /// Load the firmware module set at this 64K-aligned base inside the
    /// main region, instead of the first 64K page past the title image.
    /// A spawned child's firmware set loads at the same base.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u64)]
    pub prx_base: Option<u64>,
    /// Run the LLE path of each module_start the boot stubs to CELL_OK.
    #[arg(long)]
    pub disable_module_start_hle_stubs: bool,
    /// Serve this console identity instead of the committed synthetic
    /// one: product code, product sub code and MAC address, such as
    /// 0x84,0x8,02:00:00:00:00:01. Never commit an artifact of such a run.
    #[arg(long, value_name = "CODE,SUB_CODE,MAC")]
    pub console_identity: Option<ConsoleIdentityOverride>,
}

impl BootOverrideArgs {
    /// The set the run identity carries and the boot applies.
    pub(crate) fn overrides(&self) -> BootOverrides {
        BootOverrides {
            skip_module_start: self.skip_module_start,
            force_system_authid: self.force_system_authid,
            prx_base: self.prx_base,
            disable_module_start_hle_stubs: self.disable_module_start_hle_stubs,
            console_identity: self.console_identity,
        }
    }
}

/// The flags and values from which [`BootOverrideArgs`] parses `overrides`.
pub(crate) fn override_flags(overrides: &BootOverrides) -> Vec<(&'static str, Option<String>)> {
    let BootOverrides {
        skip_module_start,
        force_system_authid,
        prx_base,
        disable_module_start_hle_stubs,
        console_identity,
    } = *overrides;
    let mut out = Vec::new();
    if skip_module_start {
        out.push(("--skip-module-start", None));
    }
    if force_system_authid {
        out.push(("--force-system-authid", None));
    }
    if let Some(base) = prx_base {
        out.push(("--prx-base", Some(format!("0x{base:x}"))));
    }
    if disable_module_start_hle_stubs {
        out.push(("--disable-module-start-hle-stubs", None));
    }
    if let Some(identity) = console_identity {
        out.push(("--console-identity", Some(identity.to_string())));
    }
    out
}

/// Where a boot puts the text that the guest prints.
#[derive(Debug, Clone, Default, clap::Args)]
pub(crate) struct GuestOutputArgs {
    /// Do not show the text that the guest prints. Without this flag or
    /// --quiet, each line of it goes to stderr after the prefix `guest: `.
    #[arg(long)]
    pub no_guest_output: bool,
    /// Write the bytes that the guest prints to this file, unchanged, also
    /// when the text is not shown.
    #[arg(long, value_name = "FILE")]
    pub guest_output: Option<PathBuf>,
}

/// Where a boot keeps its log, and what the log has.
#[derive(Debug, Clone, Default, clap::Args)]
pub(crate) struct BootLogArgs {
    /// Write no log of this boot.
    #[arg(long, conflicts_with = "log_dir")]
    pub no_log: bool,
    /// Keep the logs of the last boots in this directory, instead of
    /// `log/` in the directory that encloses the PS3 VFS root.
    #[arg(long, value_name = "DIR")]
    pub log_dir: Option<PathBuf>,
    /// Write CellGov's messages down to this level to the log. The option never
    /// filters `kernel.tty`, `game.tty` or the guest's lines in `timeline.log`.
    /// The recent calls are written at every level.
    #[arg(long, value_enum, value_name = "LEVEL", default_value_t)]
    pub log_level: LogLevelArg,
}

/// The lowest level that `--log-level` selects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum LogLevelArg {
    /// What ended the run.
    Fatal,
    /// Also what failed while the run went on.
    Error,
    /// Also each stubbed or assumed result.
    Warn,
    /// Also the boot stages and the summaries.
    #[default]
    Info,
    /// Also each call of the guest, and other details.
    Debug,
    /// Also each step, if the boot has `--trace`.
    Trace,
}

impl From<LogLevelArg> for Level {
    fn from(arg: LogLevelArg) -> Self {
        match arg {
            LogLevelArg::Fatal => Self::Fatal,
            LogLevelArg::Error => Self::Error,
            LogLevelArg::Warn => Self::Warn,
            LogLevelArg::Info => Self::Info,
            LogLevelArg::Debug => Self::Debug,
            LogLevelArg::Trace => Self::Trace,
        }
    }
}

impl BootLogArgs {
    /// Keeps the lines that the command prints from here on for its log.
    pub(crate) fn hold(&self) {
        if !self.no_log {
            crate::boot_log::hold();
        }
    }

    /// Starts the log of the boot; see [`crate::boot_log::open`].
    pub(crate) fn open(&self, vfs_root: &Path, subject: &Subject) -> Option<GuestLog> {
        if self.no_log {
            return None;
        }
        crate::boot_log::open(&self.directory(vfs_root), subject, self.log_level.into())
    }

    pub(crate) fn directory(&self, vfs_root: &Path) -> PathBuf {
        match &self.log_dir {
            Some(dir) => dir.clone(),
            None => crate::cli::keys::install_root_of(vfs_root).join("log"),
        }
    }
}

#[cfg(test)]
#[path = "tests/override_parse_tests.rs"]
mod override_parse_tests;

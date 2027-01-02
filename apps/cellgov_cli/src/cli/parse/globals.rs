//! Refuses a global flag that the typed command does not read.
//! Clap propagates flags that precede the subcommand after it checks conflicts.
//! This module checks those flags on the parsed command tree.

use super::diff::OutputFormat;
use super::store::{FirmwareCommand, KeysCommand, TitleCommand};
use super::tree::{Cli, Command};

/// The global flags that one command reads. The command refuses the others.
///
/// It has no default, so a declaration states every flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GlobalsRead {
    /// The command resolves a PS3 VFS root.
    pub vfs_root: bool,
    /// The command prints a report that `--format` selects the form of.
    pub format: bool,
    /// The command prints something that `--quiet` stops.
    pub quiet: bool,
    /// The command prints more with `--verbose`.
    pub verbose: bool,
    /// The command draws a progress bar.
    pub force_ansi: bool,
}

/// A command that declares the global flags that it reads.
///
/// An enum of verbs matches each verb by name, without a wildcard arm.
pub(crate) trait ReadsGlobals {
    fn globals_read(&self) -> GlobalsRead;
}

/// Why a command refuses the global flags that were typed with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlobalRefusal {
    /// The command does not read this flag.
    Unread(&'static str),
    /// `--output` and `--vfs-root` both name a root.
    TwoRoots,
}

impl GlobalRefusal {
    /// The message of the refusal. `path` is the words of the command below `cellgov`.
    pub(crate) fn text(self, path: &str) -> String {
        match self {
            Self::Unread(flag) => format!("`{path}` does not read `{flag}`"),
            Self::TwoRoots => "--output and --vfs-root both name a root; pass one. --output is \
                               the store root, --vfs-root the PS3 mount one level inside it."
                .to_string(),
        }
    }
}

pub(crate) fn global_refusal(cli: &Cli) -> Option<GlobalRefusal> {
    let g = &cli.globals;
    let reads = cli.command.globals_read();
    if g.vfs_root.is_some() && !reads.vfs_root {
        return Some(GlobalRefusal::Unread("--vfs-root"));
    }
    if g.vfs_root.is_some() && names_its_own_store_root(&cli.command) {
        return Some(GlobalRefusal::TwoRoots);
    }
    if g.format != OutputFormat::Human && !reads.format {
        return Some(GlobalRefusal::Unread("--format"));
    }
    if g.quiet && !reads.quiet {
        return Some(GlobalRefusal::Unread("--quiet"));
    }
    if g.verbose && !reads.verbose {
        return Some(GlobalRefusal::Unread("--verbose"));
    }
    if g.force_ansi && !reads.force_ansi {
        return Some(GlobalRefusal::Unread("--force-ansi"));
    }
    None
}

/// Whether `--output` on this command already names a store root.
fn names_its_own_store_root(command: &Command) -> bool {
    match command {
        Command::Firmware(FirmwareCommand::Install(a)) => a.output.output.is_some(),
        Command::Firmware(
            FirmwareCommand::List
            | FirmwareCommand::Show { .. }
            | FirmwareCommand::Verify { .. }
            | FirmwareCommand::VerifyPups { .. }
            | FirmwareCommand::Kernels
            | FirmwareCommand::Uninstall(_),
        ) => false,
        Command::Title(title) => match title {
            TitleCommand::Install(a) => a.output.output.is_some(),
            TitleCommand::InstallUpdate(a) => a.output.output.is_some(),
            TitleCommand::Uninstall(a) => a.output.output.is_some(),
            TitleCommand::List | TitleCommand::Show { .. } | TitleCommand::Verify { .. } => false,
        },
        Command::Keys(keys) => match keys {
            KeysCommand::Show { output, .. } | KeysCommand::Remove { output } => {
                output.output.is_some()
            }
            KeysCommand::Import(a) => a.output.output.is_some(),
        },
        Command::Status
        | Command::SelfCmd(_)
        | Command::Boot(_)
        | Command::Log(_)
        | Command::Diff(_)
        | Command::Explore(_)
        | Command::Scenario(_)
        | Command::Ps3(_)
        | Command::Dev(_) => false,
    }
}

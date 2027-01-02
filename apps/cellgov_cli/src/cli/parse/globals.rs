//! Refuses a global flag that the typed command does not read.
//! Clap propagates flags that precede the subcommand after it checks conflicts.
//! This module checks those flags on the parsed command tree.

use super::tree::{Cli, OutputFormat};
use crate::commands::Command;

/// Whether a command reads one global flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reads {
    Yes,
    No,
    /// The command reads the flag, but not with these arguments, which were typed.
    NotWith(&'static [&'static str]),
    /// The command reads the flag only with this argument, which was not typed.
    NotWithout(&'static str),
    /// The command reads the flag only when `--format` selects the human report.
    HumanOnly,
}

impl Reads {
    /// [`Reads::NotWith`] these arguments if they were `typed`, else [`Reads::Yes`].
    pub(crate) fn unless(typed: bool, arguments: &'static [&'static str]) -> Self {
        if typed {
            Self::NotWith(arguments)
        } else {
            Self::Yes
        }
    }

    /// [`Reads::Yes`] if this argument was `typed`, else [`Reads::NotWithout`] it.
    pub(crate) fn only_with(typed: bool, argument: &'static str) -> Self {
        if typed {
            Self::Yes
        } else {
            Self::NotWithout(argument)
        }
    }

    fn refusal(self, flag: &'static str, format: OutputFormat) -> Option<GlobalRefusal> {
        match self {
            Self::Yes => None,
            Self::No => Some(GlobalRefusal::Unread(flag)),
            Self::NotWith(arguments) => Some(GlobalRefusal::UnreadWith { flag, arguments }),
            Self::NotWithout(argument) => Some(GlobalRefusal::UnreadWithout { flag, argument }),
            Self::HumanOnly => match format {
                OutputFormat::Human => None,
                OutputFormat::Json => Some(GlobalRefusal::UnreadWith {
                    flag,
                    arguments: &["--format json"],
                }),
            },
        }
    }
}

/// The global flags that one command reads. The command refuses the others.
///
/// It has no default, so a declaration states every flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GlobalsRead {
    /// The command resolves a PS3 VFS root.
    pub vfs_root: Reads,
    /// The command prints a report that `--format` selects the form of.
    pub format: Reads,
    /// The command prints something that `--quiet` stops.
    pub quiet: Reads,
    /// The command prints more with `--verbose`.
    pub verbose: Reads,
    /// The command draws a progress bar that can animate.
    pub force_ansi: Reads,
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
    /// The command does not read this flag when it has these arguments.
    UnreadWith {
        flag: &'static str,
        arguments: &'static [&'static str],
    },
    /// The command does not read this flag when it does not have this argument.
    UnreadWithout {
        flag: &'static str,
        argument: &'static str,
    },
    /// `--output` and `--vfs-root` both name a root.
    TwoRoots,
}

impl GlobalRefusal {
    /// The message of the refusal. `path` is the words of the command below `cellgov`.
    pub(crate) fn text(self, path: &str) -> String {
        match self {
            Self::Unread(flag) => format!("`{path}` does not read `{flag}`"),
            Self::UnreadWith { flag, arguments } => format!(
                "`{path}` with `{}` does not read `{flag}`",
                arguments.join("` and `")
            ),
            Self::UnreadWithout { flag, argument } => {
                format!("`{path}` without `{argument}` does not read `{flag}`")
            }
            Self::TwoRoots => "--output and --vfs-root both name a root; pass one. --output is \
                               the store root, --vfs-root the PS3 mount one level inside it."
                .to_string(),
        }
    }
}

pub(crate) fn global_refusal(cli: &Cli) -> Option<GlobalRefusal> {
    let g = &cli.globals;
    let reads = cli.command.globals_read();
    let vfs_root = g.vfs_root.is_some();
    let format = g.format != OutputFormat::Human;
    let two_roots = vfs_root && names_its_own_store_root(&cli.command);
    let unread =
        |typed: bool, reads: Reads, flag| typed.then(|| reads.refusal(flag, g.format)).flatten();
    unread(vfs_root, reads.vfs_root, "--vfs-root")
        .or_else(|| two_roots.then_some(GlobalRefusal::TwoRoots))
        .or_else(|| unread(format, reads.format, "--format"))
        .or_else(|| unread(g.quiet, reads.quiet, "--quiet"))
        .or_else(|| unread(g.verbose, reads.verbose, "--verbose"))
        .or_else(|| unread(g.force_ansi, reads.force_ansi, "--force-ansi"))
}

/// Whether `--output` on this command already names a store root.
fn names_its_own_store_root(command: &Command) -> bool {
    let output = match command {
        Command::Firmware(command) => command.store_output(),
        Command::Title(command) => command.store_output(),
        Command::Keys(command) => command.store_output(),
        Command::Status(_)
        | Command::SelfCmd(_)
        | Command::Boot(_)
        | Command::Log(_)
        | Command::Diff(_)
        | Command::Explore(_)
        | Command::Scenario(_)
        | Command::Ps3(_)
        | Command::Dev(_) => None,
    };
    output.is_some_and(|output| output.output.is_some())
}

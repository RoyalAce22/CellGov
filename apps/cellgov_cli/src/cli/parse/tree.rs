//! The clap types of the root and its global flags.

use clap::Parser;

use crate::cli::confirm::Answers;
use crate::commands::Command;

/// Human tables or one JSON document.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum OutputFormat {
    #[default]
    Human,
    Json,
}

/// The deterministic oracle's one command-line entry point.
#[derive(Debug, Parser)]
#[command(
    name = "cellgov",
    bin_name = "cellgov",
    version,
    about = "Deterministic PS3 oracle: install a PS3 game, boot it, and diff the result.",
    long_about = None,
    propagate_version = true,
    disable_help_subcommand = false,
    after_help = crate::cli::exit_codes::CONTRACT,
)]
pub(crate) struct Cli {
    #[command(flatten)]
    pub globals: Globals,
    #[command(subcommand)]
    pub command: Command,
}

const VFS_ROOT_HELP: &str = if cfg!(feature = "decrypt") {
    "PS3 VFS root; NPDRM inputs resolve their RAP and the key vault under it \
     (default: CELLGOV_PS3_VFS_ROOT, then vfs/dev_hdd0)"
} else {
    "PS3 VFS root (default: CELLGOV_PS3_VFS_ROOT, then vfs/dev_hdd0)"
};

/// The global flags. Each parses in any position, and a command can refuse one that it does not read.
#[derive(Debug, Clone, Default, clap::Args)]
#[command(next_help_heading = "Global options")]
pub(crate) struct Globals {
    #[arg(long, global = true, value_name = "DIR", help = VFS_ROOT_HELP)]
    pub vfs_root: Option<std::path::PathBuf>,
    /// Report rendering.
    #[arg(long, global = true, value_enum, default_value_t = OutputFormat::Human)]
    pub format: OutputFormat,
    /// Suppress progress and other non-essential stderr.
    #[arg(long, global = true)]
    pub quiet: bool,
    /// Print more detail about what the command did.
    #[arg(short = 'v', long, global = true)]
    pub verbose: bool,
    /// Never emit SGR colour sequences.
    #[arg(long, global = true)]
    pub no_color: bool,
    /// Never render a progress bar.
    #[arg(long, global = true)]
    pub no_progress: bool,
    /// Assume a Windows console with no VT marker processes ANSI sequences.
    #[arg(long, global = true)]
    pub force_ansi: bool,
    /// Never prompt; a needed confirmation becomes a usage error.
    #[arg(long, global = true)]
    pub no_input: bool,
    /// Answer every confirmation prompt yes.
    #[arg(short = 'y', long, global = true)]
    pub yes: bool,
}

impl Globals {
    /// Returns the render flags for a progress bar.
    /// `json` is always false because no command that renders a bar accepts `--format`.
    pub fn render(&self) -> cellgov_terminal::caps::RenderFlags {
        cellgov_terminal::caps::RenderFlags {
            no_progress: self.no_progress,
            no_color: self.no_color,
            quiet: self.quiet,
            json: false,
            force_ansi: self.force_ansi,
        }
    }
    /// Returns how the command answers its confirmation prompts.
    pub fn answers(&self) -> Answers {
        Answers {
            yes: self.yes,
            no_input: self.no_input,
        }
    }
}

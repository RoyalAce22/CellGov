//! The arguments of `cellgov log`.

use super::globals::{GlobalsRead, ReadsGlobals};
use std::path::PathBuf;

/// `cellgov log ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum LogCommand {
    /// Put the log files of a boot into one `.tar.gz` file.
    Share(LogShareArgs),
}

impl ReadsGlobals for LogCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Share(args) => args.globals_read(),
        }
    }
}

/// `cellgov log share`
#[derive(Debug, clap::Args)]
#[command(after_help = "The bundle has no memory dump.")]
pub(crate) struct LogShareArgs {
    /// The folder name of the run (default: the newest run).
    #[arg(value_name = "RUN")]
    pub run: Option<String>,
    /// Write the bundle to this file, which must not exist.
    #[arg(long, value_name = "FILE")]
    pub output: PathBuf,
    /// The directory with the logs, if the boot had `--log-dir` (default:
    /// `log/` in the directory that encloses the PS3 VFS root).
    #[arg(long, value_name = "DIR")]
    pub log_dir: Option<PathBuf>,
}

impl ReadsGlobals for LogShareArgs {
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

//! The arguments of `cellgov log`.

use std::path::PathBuf;

/// `cellgov log ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum LogCommand {
    /// Put the log files of a boot into one `.tar.gz` file.
    Share(LogShareArgs),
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

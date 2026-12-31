//! The arguments of `cellgov log`.

use std::path::PathBuf;

/// `cellgov log ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum LogCommand {
    /// Make a copy of a boot log that you can send to another person.
    Share(LogShareArgs),
}

/// What a copy does not have, as help text.
const LEFT_OUT: &str = "\
The copy is one text file with CellGov.log and then the guest's text. It
masks user names and what looks like an identifier or an address of a
console, and it leaves out each dump of guest memory. Its head lists what
was taken out. The log itself does not change.

No filter finds everything. Read the copy before you send it.";

/// `cellgov log share`
#[derive(Debug, clap::Args)]
#[command(after_help = LEFT_OUT)]
pub(crate) struct LogShareArgs {
    /// The folder name of the run (default: the newest run).
    #[arg(value_name = "RUN")]
    pub run: Option<String>,
    /// Write the copy to this file, which must not exist.
    #[arg(long, value_name = "FILE")]
    pub output: PathBuf,
    /// The directory with the logs, if the boot had `--log-dir` (default:
    /// `log/` in the directory that encloses the PS3 VFS root).
    #[arg(long, value_name = "DIR")]
    pub log_dir: Option<PathBuf>,
}

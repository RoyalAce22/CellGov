//! `cellgov log share`.

use std::fs::File;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use crate::boot_log;
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::title::resolve_ps3_vfs_root;
use crate::commands::boot::BootLogArgs;

pub(super) const EXAMPLES: Examples = Examples {
    path: "log share",
    lines: &[
        "cellgov log share --output boot.tar.gz",
        "cellgov log share 20261225T120626.345Z-TEST00000-fw4.93-p4242 --output boot.tar.gz",
    ],
};

/// `cellgov log share`
#[derive(Debug, clap::Args)]
#[command(after_help = "The bundle has no memory dump.")]
pub(crate) struct ShareArgs {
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

impl ReadsGlobals for ShareArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::unless(self.log_dir.is_some(), &["--log-dir"]),
            format: Reads::No,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

/// Puts the log files of a run into one file for another person.
///
/// # Errors
///
/// Returns an error in these cases:
///
/// - [`boot_log::share()`] gives no bundle.
/// - The output file, or a gzip file with its name, exists.
/// - The host refuses to write the output file.
/// - `--log-dir` is absent and the PS3 VFS root does not resolve.
pub(super) fn run(args: &ShareArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let failed = |error: String| CommandError::failed(format!("log share: {error}"));
    let logs = match &args.log_dir {
        Some(dir) => dir.clone(),
        None => {
            BootLogArgs::default().directory(&resolve_ps3_vfs_root(globals.vfs_root.as_deref())?)
        }
    };
    let bundle =
        boot_log::share(&logs, args.run.as_deref()).map_err(|error| failed(error.to_string()))?;
    write_new(&args.output, &bundle.bytes).map_err(failed)?;
    println!("run       {}", bundle.run);
    println!("bundle    {}", args.output.display());
    Ok(CommandExitCode::SUCCESS)
}

/// Writes `bytes` to a new file at `path`. It keeps a file that is already
/// there, which can be a log.
///
/// It also refuses `path` if a gzip file with its name is there, which can be a
/// compressed log. A plain file with the name of that log hides it, and a later
/// boot compresses the file into its place.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let refused = |path: &Path, error: std::io::Error| match error.kind() {
        ErrorKind::AlreadyExists => {
            format!(
                "{} exists already; give --output a new file",
                path.display()
            )
        }
        _ => format!("write {}: {error}", path.display()),
    };
    let mut gzip = path.as_os_str().to_owned();
    gzip.push(cellgov_log::GZIP);
    let gzip = PathBuf::from(gzip);
    if gzip.try_exists().map_err(|error| refused(&gzip, error))? {
        return Err(refused(&gzip, ErrorKind::AlreadyExists.into()));
    }
    let mut file = File::create_new(path).map_err(|error| refused(path, error))?;
    file.write_all(bytes).map_err(|error| {
        // No program opens a partial bundle, so remove the file. The user gets
        // the refusal of the write, whatever the removal gives.
        drop(file);
        let _ = std::fs::remove_file(path);
        format!("write {}: {error}", path.display())
    })
}

#[cfg(test)]
#[path = "tests/share_tests.rs"]
mod tests;

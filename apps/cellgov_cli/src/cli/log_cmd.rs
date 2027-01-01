//! `cellgov log`.

use std::fs::File;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use crate::boot_log;
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{BootLogArgs, LogShareArgs};

/// Puts the log files of a run into one file for another person.
///
/// # Errors
///
/// Returns an error in these cases:
///
/// - [`boot_log::share()`] gives no bundle.
/// - The output file, or a gzip file with its name, exists.
/// - The host refuses to write the output file.
pub(crate) fn share(args: &LogShareArgs, vfs_root: &Path) -> Result<CommandExitCode, CommandError> {
    let failed = |error: String| CommandError::failed(format!("log share: {error}"));
    let log = BootLogArgs {
        log_dir: args.log_dir.clone(),
        ..BootLogArgs::default()
    };
    let bundle = boot_log::share(&log.directory(vfs_root), args.run.as_deref())
        .map_err(|error| failed(error.to_string()))?;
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

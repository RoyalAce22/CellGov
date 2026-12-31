//! `cellgov log`.

use std::fs::File;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use cellgov_ps3_abi::format::hdd0::HOME_DIR;

use crate::boot_log;
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{BootLogArgs, LogShareArgs};

/// Writes a copy of a run for another person, and prints what the copy leaves
/// out.
///
/// # Errors
///
/// Returns an error in these cases:
///
/// - [`boot_log::share()`] gives no copy.
/// - The output file, or a gzip file with its name, exists.
/// - The host refuses to write the output file.
pub(crate) fn share(args: &LogShareArgs, vfs_root: &Path) -> Result<CommandExitCode, CommandError> {
    let failed = |error: String| CommandError::failed(format!("log share: {error}"));
    let store = crate::cli::keys::install_root_of(vfs_root);
    let log = BootLogArgs {
        no_log: false,
        log_dir: args.log_dir.clone(),
    };
    let copy = boot_log::share(
        &log.directory(vfs_root),
        args.run.as_deref(),
        &store,
        vfs_root,
    )
    .map_err(|error| failed(error.to_string()))?;
    write_new(&args.output, &copy.text).map_err(failed)?;
    println!("run       {}", copy.run);
    for line in &copy.summary {
        println!("{line}");
    }
    println!("copy      {}", args.output.display());
    let home = vfs_root.join(HOME_DIR);
    // A log in `--log-dir` can come from a boot with another VFS root.
    if !home.is_dir() {
        eprintln!(
            "log share: {} is not there, so the copy can have the name of a user of the console",
            home.display()
        );
    }
    eprintln!(
        "log share: no filter finds everything, so read {} before you send it",
        args.output.display()
    );
    Ok(CommandExitCode::SUCCESS)
}

/// Writes `text` to a new file at `path`. It keeps a file that is already
/// there, which can be a log.
///
/// It also refuses `path` if a gzip file with its name is there, which can be a
/// compressed log. A plain copy with the name of that log hides it, and a later
/// boot compresses the copy into its place.
fn write_new(path: &Path, text: &str) -> Result<(), String> {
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
    gzip.push(boot_log::GZIP);
    let gzip = PathBuf::from(gzip);
    if gzip.try_exists().map_err(|error| refused(&gzip, error))? {
        return Err(refused(&gzip, ErrorKind::AlreadyExists.into()));
    }
    let mut file = File::create_new(path).map_err(|error| refused(path, error))?;
    file.write_all(text.as_bytes()).map_err(|error| {
        // The head of a partial copy does not fit its text, so remove the file.
        // The user gets the refusal of the write, whatever the removal gives.
        drop(file);
        let _ = std::fs::remove_file(path);
        format!("write {}: {error}", path.display())
    })
}

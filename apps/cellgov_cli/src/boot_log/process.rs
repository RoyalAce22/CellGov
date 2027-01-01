//! Gives the log of a boot what only the command knows: its build, its command
//! line and the ends of its process.

use std::path::{Path, PathBuf};

use cellgov_boot::GuestStream;
use cellgov_compare::ConsoleIdentityOverride;
use cellgov_log::{
    Build, CommandLine, Level, Mask, Program, ShareError, SharedCopy, Subject, TtyLog,
};
use cellgov_terminal::ending::{record_ends, EndRecorder};

use super::terminal::show_warning;
use super::users::console_users;
use crate::guest_output::{GuestOutputError, GuestReceiver};

const IDENTITY_FLAG: &str = "--console-identity";

/// The build of this program.
const BUILD: Build = Build {
    version: env!("CARGO_PKG_VERSION"),
    commit: env!("BUILD_COMMIT"),
    changed: env!("BUILD_CHANGED"),
    debug: cfg!(debug_assertions),
    decrypt: cfg!(feature = "decrypt"),
};

/// The command line of this process.
fn command_line() -> CommandLine {
    let args = std::env::args_os().map(|arg| arg.to_string_lossy().into_owned());
    let args: Vec<String> = args.collect();
    let identities = identities(&args);
    CommandLine { args, identities }
}

/// Each spelling of the console identities that `args` gives: the argument,
/// and the form that the boot prints.
fn identities(args: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        let value = match arg.strip_prefix(IDENTITY_FLAG) {
            Some("") => args.get(index + 1).map(String::as_str),
            Some(rest) => rest.strip_prefix('='),
            None => None,
        };
        let Some(value) = value else { continue };
        if let Ok(identity) = value.parse::<ConsoleIdentityOverride>() {
            found.extend([value.to_string(), identity.to_string()]);
        }
    }
    found
}

/// The mask for the text of this process. `store` encloses the PS3 VFS root.
/// `paths` are host paths that the command line does not have.
pub(crate) fn mask_of_process(store: &Path, paths: &[PathBuf]) -> Mask {
    Mask::of_process(store, paths, &command_line())
}

/// Keeps the messages from here on for the log that [`open`] starts, with the
/// lines of a progress bar that is plain text.
pub(crate) fn hold() {
    cellgov_log::hold(show_warning);
    cellgov_terminal::progress::copy_plain_lines(|line| cellgov_log::copy(Level::Info, line));
}

/// Starts the log of a boot of `subject` in `log_dir`, if [`hold`] ran; see
/// [`cellgov_log::open`]. The log then gets each panic of the process, and its end by
/// Ctrl-C.
pub(crate) fn open(log_dir: &Path, store: &Path, subject: &Subject) -> Option<TtyLog> {
    let program = Program {
        build: BUILD,
        command: command_line(),
    };
    cellgov_log::open(log_dir, store, subject, &program, || {
        record_ends(EndRecorder {
            panicked: cellgov_log::panicked,
            interrupted: cellgov_log::interrupted,
        });
    })
}

/// Copies a run for another person; see [`cellgov_log::share()`]. The copy hides
/// the names of the users below `vfs_root`.
///
/// # Errors
///
/// Returns a [`ShareError`] if the host does not read a user, or if the library
/// gives one.
pub(crate) fn share(
    log_dir: &Path,
    run: Option<&str>,
    store: &Path,
    vfs_root: &Path,
) -> Result<SharedCopy, ShareError> {
    let users = console_users(vfs_root)?;
    cellgov_log::share(log_dir, run, store, &users, &command_line())
}

impl GuestReceiver for TtyLog {
    fn write(&mut self, _stream: GuestStream, bytes: &[u8]) {
        self.write(bytes);
    }

    /// A refused log fails no boot.
    fn finish(&mut self) -> Result<(), GuestOutputError> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/process_tests.rs"]
mod tests;

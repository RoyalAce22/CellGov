//! Gives the log of a boot what only the command knows: its build, its command
//! line and the ends of its process.

use std::path::Path;

use cellgov_boot::{GuestProcess, GuestStream};
use cellgov_log::{Build, GuestLog, Level, Mask, Program, Subject, TextSource};
use cellgov_terminal::ending::{record_ends, EndRecorder};

use super::terminal::show_warning;
use crate::guest_output::{GuestOutputError, GuestReceiver};

/// The build of this program.
const BUILD: Build = Build {
    version: env!("CARGO_PKG_VERSION"),
    commit: env!("BUILD_COMMIT"),
    changed: env!("BUILD_CHANGED"),
    debug: cfg!(debug_assertions),
    decrypt: cfg!(feature = "decrypt"),
};

/// The arguments of this process, the program first.
fn args() -> Vec<String> {
    let args = std::env::args_os().map(|arg| arg.to_string_lossy().into_owned());
    args.collect()
}

/// The mask for the documents of this process. `store` encloses the PS3 VFS
/// root.
pub(crate) fn mask_of_process(store: &Path) -> Mask {
    Mask::of_process(store, &args())
}

/// Keeps the messages from here on for the log that [`open`] starts.
pub(crate) fn hold() {
    cellgov_log::hold(show_warning);
}

/// Starts the log of a boot of `subject` in `log_dir`, if [`hold`] ran; see
/// [`cellgov_log::open`] and its `lowest`. The log then gets each panic of the
/// process, and its end by Ctrl-C.
pub(crate) fn open(log_dir: &Path, subject: &Subject, lowest: Level) -> Option<GuestLog> {
    let program = Program {
        build: BUILD,
        args: args(),
    };
    cellgov_log::open(log_dir, subject, &program, lowest, || {
        record_ends(EndRecorder {
            panicked: cellgov_log::panicked,
            interrupted: cellgov_log::interrupted,
        });
    })
}

/// The source of the text of `stream`. The threads of a process share the lines
/// of a channel.
fn source_of(stream: GuestStream) -> TextSource {
    match stream {
        GuestStream::LogicalConsole => TextSource::Kernel,
        GuestStream::Tty {
            process,
            unit: _,
            channel,
        } => TextSource::Game {
            process: match process {
                GuestProcess::Id(id) => Some(id),
                GuestProcess::Unknown => None,
            },
            channel,
        },
    }
}

impl GuestReceiver for GuestLog {
    fn write(&mut self, stream: GuestStream, bytes: &[u8]) {
        self.write(source_of(stream), bytes);
    }

    /// A refused log fails no boot.
    fn finish(&mut self) -> Result<(), GuestOutputError> {
        self.finish();
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/process_tests.rs"]
mod tests;

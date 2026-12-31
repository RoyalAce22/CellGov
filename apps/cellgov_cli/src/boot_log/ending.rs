//! The last record of a log, which says how the run ended.

use std::panic::PanicHookInfo;
use std::time::Duration;

use cellgov_terminal::ending::{record_ends, EndRecorder};

use super::lines::{copy_or_leave, finish};

/// The exit code of a process whose main thread panics.
const PANIC_EXIT: u8 = 101;

/// How the message of the last record starts.
pub(super) const ENDED: &str = "run: ended, ";

/// Where a boot stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stop {
    pub(crate) outcome: &'static str,
    pub(crate) steps: usize,
}

/// How a run ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    /// `failed` says that the command ended with an error.
    Exit {
        code: u8,
        failed: bool,
    },
    Panic,
    Interrupt,
}

impl End {
    /// The text of the last record of a run that took `time`. `stop` is where
    /// its boot stopped, if the boot got that far.
    pub(super) fn text(self, stop: Option<Stop>, time: Duration) -> String {
        let how = match (self, stop) {
            (Self::Exit { code, failed: true }, _) => format!("exit {code}, error"),
            (Self::Exit { code, .. }, None) => format!("exit {code}"),
            (Self::Exit { code, .. }, Some(Stop { outcome, steps })) => {
                format!("exit {code}, {outcome}, {steps} steps")
            }
            (Self::Panic, _) => format!("exit {PANIC_EXIT}, panic"),
            (Self::Interrupt, _) => "Ctrl-C".to_string(),
        };
        format!("{ENDED}{how}, {:.1} s", time.as_secs_f64())
    }
}

/// Gives the log each panic of the process, and its end by Ctrl-C.
pub(super) fn watch() {
    record_ends(EndRecorder {
        panicked: |info| copy_or_leave(panic_text(info)),
        interrupted: || finish(End::Interrupt),
    });
}

/// The message, the thread and the source line of a panic.
fn panic_text(info: &PanicHookInfo<'_>) -> String {
    let thread = std::thread::current();
    let name = thread.name().unwrap_or("<unnamed>");
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("a panic with no text message");
    // The mask hides the words after a path, so the place has its own line.
    let mut text = format!("panic: thread '{name}': {message}");
    if let Some(place) = info.location() {
        text.push_str(&format!("\n  at {place}"));
    }
    text
}

/// Ends the log with the exit code of the process, if there is a log.
/// `failed` says that the command ended with an error.
pub(crate) fn close(code: u8, failed: bool) {
    finish(End::Exit { code, failed });
}

/// Ends the log when a panic unwinds the main thread past this value.
///
/// The panicking thread holds no lock of the log by then, also after a panic
/// inside a write to the log.
pub(crate) struct CloseOnPanic;

impl Drop for CloseOnPanic {
    fn drop(&mut self) {
        if std::thread::panicking() {
            finish(End::Panic);
        }
    }
}

#[cfg(test)]
#[path = "tests/ending_tests.rs"]
mod tests;

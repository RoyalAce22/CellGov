//! The last record of a log, which says how the run ended.

use std::cell::Cell;
use std::panic::PanicHookInfo;
use std::time::Duration;

use crate::lines::{copy_or_leave, finish};
use crate::Level;

/// The exit code of a process whose main thread panics.
const PANIC_EXIT: u8 = 101;

/// How the message of the last record starts.
pub(crate) const ENDED: &str = "run: ended, ";

/// Where a boot stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stop {
    /// How it stopped, in a few words.
    pub outcome: &'static str,
    /// The number of steps before it.
    pub steps: usize,
}

/// How a run ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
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
    pub(crate) fn text(self, stop: Option<Stop>, time: Duration) -> String {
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

/// Copies a panic of the process to the log. It never waits for a lock, which
/// the panicking thread can hold.
pub fn panicked(info: &PanicHookInfo<'_>) {
    let level = if ENDS_THE_RUN.get() {
        Level::Fatal
    } else {
        Level::Error
    };
    copy_or_leave(level, &panic_text(info));
}

/// Ends the log when Ctrl-C ends the process, if there is a log.
pub fn interrupted() {
    finish(End::Interrupt);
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
pub fn close(code: u8, failed: bool) {
    finish(End::Exit { code, failed });
}

thread_local! {
    /// Whether a panic of this thread ends the run.
    static ENDS_THE_RUN: Cell<bool> = const { Cell::new(false) };
}

/// Ends the log when a panic unwinds the main thread past this value.
///
/// The panicking thread holds no lock of the log by then, also after a panic
/// inside a write to the log.
#[derive(Debug)]
pub struct CloseOnPanic(());

impl CloseOnPanic {
    /// Marks this thread as the one whose panic ends the run.
    #[expect(clippy::new_without_default, reason = "the call marks the thread")]
    pub fn new() -> Self {
        ENDS_THE_RUN.set(true);
        Self(())
    }
}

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

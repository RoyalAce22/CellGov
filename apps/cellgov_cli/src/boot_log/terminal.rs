//! Prints a message on the terminal, and copies it to the log of its boot.

use cellgov_log::{copy, copy_block, copy_end, recent_calls, without_marks, Level};

/// `std::println!`, with a copy of the message in the log of the boot, at
/// [`Level::Info`].
macro_rules! println {
    () => {
        $crate::boot_log::out_line($crate::boot_log::Level::Info, "")
    };
    ($($arg:tt)*) => {
        $crate::boot_log::out_line(
            $crate::boot_log::Level::Info,
            &::std::format!($($arg)*),
        )
    };
}

/// `std::eprintln!`, with a copy of the message in the log of the boot, at
/// [`Level::Info`].
macro_rules! eprintln {
    () => {
        $crate::boot_log::err_line($crate::boot_log::Level::Info, "")
    };
    ($($arg:tt)*) => {
        $crate::boot_log::err_line(
            $crate::boot_log::Level::Info,
            &::std::format!($($arg)*),
        )
    };
}

/// Prints `line` on stdout and copies it. The copy keeps the marks of
/// [`cellgov_log::memory_dump`], and the terminal does not show them.
pub(crate) fn out_line(level: Level, line: &str) {
    std::println!("{}", without_marks(line));
    copy(level, line);
}

/// Prints `line`, the end of a run, and the last calls of the run on stdout.
/// The copy is one record with both.
pub(crate) fn out_end(level: Level, line: &str) {
    std::println!("{}", without_marks(line));
    if let Some(calls) = recent_calls().text() {
        std::println!("{calls}");
    }
    copy_end(level, line);
}

/// Prints the last calls of the run on stderr. The record of the error that
/// ends the run has them in the log.
pub(crate) fn show_recent_calls() {
    if let Some(calls) = recent_calls().text() {
        std::eprintln!("{calls}");
    }
}

/// Prints `line` on stderr and copies it.
pub(crate) fn err_line(level: Level, line: &str) {
    std::eprintln!("{}", without_marks(line));
    copy(level, line);
}

/// Prints `line` on stderr with no copy. The log has no host time.
pub(crate) fn show_line(line: &str) {
    std::eprintln!("{}", without_marks(line));
}

/// Prints `lines` on stdout with no copy. The log has no host time.
pub(crate) fn show_block(lines: &[String]) {
    for line in lines {
        std::println!("{line}");
    }
}

/// Prints a warning about the log on stderr.
///
/// `std::eprintln!` panics on a closed stderr, and a refused log must not
/// stop the boot.
#[cfg(not(test))]
pub(super) fn show_warning(line: &str) {
    use std::io::Write as _;
    let _ = crate::guest_output::host_stderr().write_all(std::format!("{line}\n").as_bytes());
}

/// Prints a warning where the test harness captures it.
#[cfg(test)]
pub(super) fn show_warning(line: &str) {
    std::eprintln!("{line}");
}

/// Prints the warning `line` on stderr and copies it.
pub(crate) fn warn_line(line: &str) {
    err_line(Level::Warn, line);
}

/// Prints `lines` on stdout and copies them as one message.
pub(crate) fn out_block(level: Level, lines: &[String]) {
    for line in lines {
        std::println!("{}", without_marks(line));
    }
    copy_block(level, lines);
}

/// Prints `lines` on stderr and copies them as one message.
pub(crate) fn err_block(level: Level, lines: &[String]) {
    for line in lines {
        std::eprintln!("{}", without_marks(line));
    }
    copy_block(level, lines);
}

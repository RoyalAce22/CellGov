//! Prints a message on the terminal, and copies it to the log of its boot.

use cellgov_log::{copy, copy_block, without_marks, Level};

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
/// [`cellgov_log::guest_bytes`], and the terminal does not show them.
pub(crate) fn out_line(level: Level, line: &str) {
    std::println!("{}", without_marks(line));
    copy(level, line);
}

/// Prints `line` on stderr and copies it.
pub(crate) fn err_line(level: Level, line: &str) {
    err_line_as(level, line, line);
}

/// Prints `line` on stderr, without marks, and copies `logged` in its place.
pub(crate) fn err_line_as(level: Level, line: &str, logged: &str) {
    std::eprintln!("{}", without_marks(line));
    copy(level, logged);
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

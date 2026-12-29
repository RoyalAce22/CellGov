//! The form of a line in `CellGov.log`. `docs/reference/boot_log.md`
//! describes it for a reader of a log.

use std::fmt::Write as _;
use std::time::Duration;

/// How serious a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    /// The boot or the command failed.
    Error,
    /// The boot goes on past something that is not right.
    Warn,
    /// What a boot reports each time.
    Info,
    /// What the user asked for with a debug flag, and where the guest's text
    /// is.
    Debug,
    /// One line for each step of the guest.
    Trace,
}

impl Level {
    fn name(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
            Self::Trace => "TRACE",
        }
    }

    /// The source of a message that names none.
    fn source(self) -> &'static str {
        match self {
            Self::Error | Self::Warn | Self::Info => "boot",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }
}

/// The record of the message `text`, written `at` this time after the start
/// of the run. Each of its lines has a line end.
pub(super) fn record(at: Duration, level: Level, text: &str) -> String {
    let mut out = format!(
        "{:>5}.{:06} {:<5}",
        at.as_secs(),
        at.subsec_micros(),
        level.name()
    );
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or_default();
    if !text.is_empty() && !names_source(first) {
        let _ = write!(out, " {}:", level.source());
    }
    push_text(&mut out, first);
    for line in lines {
        out.push_str("\n             |");
        push_text(&mut out, line);
    }
    out.push('\n');
    out
}

/// `text` on one line, with an escape for each control character.
pub(super) fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' | '\r' | '\t' => out.extend(c.escape_default()),
            // Some readers end a line at these two.
            '\u{2028}' | '\u{2029}' => out.extend(c.escape_unicode()),
            c if c.is_ascii_control() => {
                let _ = write!(out, "\\x{:02x}", u32::from(c));
            }
            c if c.is_control() => out.extend(c.escape_unicode()),
            c => out.push(c),
        }
    }
    out
}

/// Adds a space and `text`, or nothing for an empty text.
fn push_text(out: &mut String, text: &str) {
    if !text.is_empty() {
        out.push(' ');
        out.push_str(&one_line(text));
    }
}

/// Whether `line` starts with a source: one or two words and a colon.
fn names_source(line: &str) -> bool {
    let Some((source, rest)) = line.split_once(':') else {
        return false;
    };
    let is_word = |word: &str| {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
    };
    (rest.is_empty() || rest.starts_with(' '))
        && source.split(' ').count() <= 2
        && source.split(' ').all(is_word)
}

#[cfg(test)]
#[path = "tests/record_tests.rs"]
mod tests;

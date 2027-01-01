//! The form of a line in `cellgov.log` and `timeline.log`.
//! `docs/reference/boot_log.md` describes it for a reader of a log.

use std::fmt::Write as _;

use cellgov_diag::Level;

use crate::guest_text::TextSource;

fn name_of(level: Level) -> &'static str {
    match level {
        Level::Fatal => "FATAL",
        Level::Error => "ERROR",
        Level::Warn => "WARN",
        Level::Info => "INFO",
        Level::Debug => "DEBUG",
        Level::Trace => "TRACE",
    }
}

/// Whether a log that has the messages down to `lowest` has one of `level`.
pub(crate) fn passes(level: Level, lowest: Level) -> bool {
    let depth = |level| match level {
        Level::Fatal => 0,
        Level::Error => 1,
        Level::Warn => 2,
        Level::Info => 3,
        Level::Debug => 4,
        Level::Trace => 5,
    };
    depth(level) <= depth(lowest)
}

/// The source of a message of `level` that names none.
fn source_of(level: Level) -> &'static str {
    match level {
        Level::Fatal | Level::Error | Level::Warn | Level::Info => "boot",
        Level::Debug => "debug",
        Level::Trace => "trace",
    }
}

/// The record of the message `text`, written after `step` steps. `step` is
/// `None` for a message with no place among the steps. Each line of the record
/// has a line end.
pub(crate) fn record(step: Option<u64>, level: Level, text: &str) -> String {
    let step = step.map_or_else(|| "-".to_owned(), |step| step.to_string());
    let mut out = format!("{step:>12} {:<5}", name_of(level));
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or_default();
    if !text.is_empty() && !names_source(first) {
        let _ = write!(out, " {}:", source_of(level));
    }
    push_text(&mut out, first);
    out.push('\n');
    for line in lines {
        push_further(&mut out, line);
    }
    out
}

/// The line that `source` printed, complete after `step` steps, with a line
/// end.
pub(crate) fn guest_line(step: u64, source: TextSource, text: &str) -> String {
    let space = if text.is_empty() { "" } else { " " };
    format!("{step:>12} TEXT  {source}:{space}{text}\n")
}

/// The lines of `text` as further lines of a record.
pub(crate) fn further_lines(text: &str) -> String {
    let mut out = String::new();
    for line in text.split('\n') {
        push_further(&mut out, line);
    }
    out
}

fn push_further(out: &mut String, line: &str) {
    out.push_str("             |");
    push_text(out, line);
    out.push('\n');
}

/// `text` on one line, with an escape for each control character.
pub(crate) fn one_line(text: &str) -> String {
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

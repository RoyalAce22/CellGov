//! The form of a line in `CellGov.log` and `debug.log`. `docs/reference/boot_log.md`
//! describes it for a reader of a log.

use std::fmt::Write as _;
use std::time::Duration;

use crate::shown_bytes::{message_parts, MessagePart};

/// How serious a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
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
pub fn record(at: Duration, level: Level, text: &str) -> String {
    let mut out = format!(
        "{:>5}.{:06} {:<5}",
        at.as_secs(),
        at.subsec_micros(),
        level.name()
    );
    let text = in_log(text);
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

/// The message of the record of `level` that starts with `line`, or `None` for
/// a record of another level and for a further line of a record. [`record`]
/// writes this form.
pub fn message_of(line: &str, level: Level) -> Option<&str> {
    // The time is before the first space. A further line has a `|` there.
    let (time, rest) = line.trim_start().split_once(' ')?;
    if time == "|" {
        return None;
    }
    rest.strip_prefix(&format!("{:<5} ", level.name()))
}

/// `text` with `<bytes 4: 0x60000000>` for a part that [`guest_bytes`] marks.
///
/// An escape breaks each such form in the unmarked text. An escape also replaces
/// each `>` in a marked part. Thus a reader can find each part and its end.
///
/// [`guest_bytes`]: crate::shown_bytes::guest_bytes
fn in_log(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for part in message_parts(text) {
        match part {
            MessagePart::Text(text) => push_escaped(&mut out, text),
            MessagePart::GuestBytes { count, shown } => {
                let shown = one_line(shown).replace('>', "\\x3e");
                let _ = write!(out, "{BYTES}{count}: {shown}>");
            }
        }
    }
    out
}

/// Adds `text` to `out`, with an escape for each [`BYTES`] form in it.
fn push_escaped(out: &mut String, mut text: &str) {
    while let Some(found) = find_bytes(text) {
        out.push_str(found.before);
        out.push_str("\\x3c");
        text = &text[found.before.len() + 1..];
    }
    out.push_str(text);
}

/// The start of the form of a marked part in a log.
const BYTES: &str = "<bytes ";

/// The first marked part in a line of a log.
#[derive(Debug, PartialEq, Eq)]
pub struct FoundBytes<'a> {
    /// The text before the part.
    pub before: &'a str,
    /// How many bytes of guest memory the part shows.
    pub count: u64,
    /// The text after the part, or `None` if the line ends inside the part.
    pub after: Option<&'a str>,
}

/// The first marked part of `line`, or `None` if it has none.
pub fn find_bytes(line: &str) -> Option<FoundBytes<'_>> {
    line.match_indices(BYTES).find_map(|(at, form)| {
        // A search for the colon through the whole line, at each start of the
        // form, would be quadratic in the length of the line.
        let form = &line[at + form.len()..];
        let (count, shown) = form.split_at(form.find(|c: char| !c.is_ascii_digit())?);
        let shown = shown.strip_prefix(": ")?;
        Some(FoundBytes {
            before: &line[..at],
            count: count.parse().ok()?,
            after: shown.split_once('>').map(|(_, after)| after),
        })
    })
}

/// `text` on one line, with an escape for each control character.
pub fn one_line(text: &str) -> String {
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

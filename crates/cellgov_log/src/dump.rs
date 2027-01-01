//! Marks the dumps of guest memory in a message, which go to a file of their
//! own.
//!
//! [`without_marks`] gives the text for a reader. The marks are noncharacters
//! of Unicode, which no other text has a use for.

use std::borrow::Cow;

use crate::folder::MEMORY_FILE;

/// Starts a dump. The number of guest bytes follows it.
const OPEN: char = '\u{fdd0}';
/// Stands between the number of bytes and their text.
const SHOWN: char = '\u{fdd1}';
/// Ends a dump.
const CLOSE: char = '\u{fdd2}';

const MARKS: [char; 3] = [OPEN, SHOWN, CLOSE];

/// A part of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part<'a> {
    Text(&'a str),
    /// A dump: how many bytes it shows, and its text.
    Dump(u64, &'a str),
}

/// Marks `shown` as a dump of `count` bytes of guest memory.
pub fn memory_dump(count: u64, shown: &str) -> String {
    let shown = shown.replace(MARKS, "");
    format!("{OPEN}{count}{SHOWN}{shown}{CLOSE}")
}

/// The parts of `message` in order. A dump that has no end mark goes to the end
/// of `message`.
fn parts(message: &str) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let mut rest = message;
    while let Some((before, after)) = rest.split_once(MARKS) {
        if !before.is_empty() {
            parts.push(Part::Text(before));
        }
        let opens = rest[before.len()..].starts_with(OPEN);
        let numbered = after.split_once(SHOWN);
        let count = numbered.and_then(|(count, _)| count.parse().ok());
        rest = match (numbered, count) {
            (Some((_, after)), Some(count)) if opens => {
                let (shown, after) = after.split_once(CLOSE).unwrap_or((after, ""));
                parts.push(Part::Dump(count, shown));
                after
            }
            // A mark of a text that this module did not make.
            _ => after,
        };
    }
    if !rest.is_empty() {
        parts.push(Part::Text(rest));
    }
    parts
}

/// `message` as a reader sees it.
pub fn without_marks(message: &str) -> Cow<'_, str> {
    if !message.contains(MARKS) {
        return message.into();
    }
    let texts = parts(message).into_iter().map(|part| match part {
        Part::Text(text) => text.to_string(),
        Part::Dump(_, shown) => shown.replace(MARKS, ""),
    });
    texts.collect::<String>().into()
}

/// `message` with the name of [`MEMORY_FILE`] in the place of each dump, or
/// `None` if it has no dump.
pub(crate) fn without_dumps(message: &str) -> Option<String> {
    let parts = parts(message);
    if !parts.iter().any(|part| matches!(part, Part::Dump(..))) {
        return None;
    }
    let texts = parts.into_iter().map(|part| match part {
        Part::Text(text) => text.to_string(),
        Part::Dump(count, _) => format!("<{count} bytes in {MEMORY_FILE}>"),
    });
    Some(texts.collect())
}

#[cfg(test)]
#[path = "tests/dump_tests.rs"]
mod tests;

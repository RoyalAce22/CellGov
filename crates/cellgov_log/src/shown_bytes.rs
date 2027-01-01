//! Marks the parts of a message that show bytes of the guest's memory.
//!
//! A message with marks is for a caller that must know these parts, such as
//! the log of a boot. [`without_marks`] gives the text for a reader. The marks
//! are noncharacters of Unicode, which no other text has a use for.

/// Starts a part. The number of guest bytes follows it.
const OPEN: char = '\u{fdd0}';
/// Stands between the number of bytes and their text.
const SHOWN: char = '\u{fdd1}';
/// Ends a part.
const CLOSE: char = '\u{fdd2}';

const MARKS: [char; 3] = [OPEN, SHOWN, CLOSE];

/// A part of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessagePart<'a> {
    /// Text that shows no byte of guest memory.
    Text(&'a str),
    /// A text for bytes of guest memory.
    GuestBytes {
        /// How many bytes the text shows.
        count: u64,
        /// The bytes as text, for example in hexadecimal.
        shown: &'a str,
    },
}

/// Marks `shown` as the text for `count` bytes of guest memory.
pub fn guest_bytes(count: u64, shown: &str) -> String {
    let shown = shown.replace(MARKS, "");
    format!("{OPEN}{count}{SHOWN}{shown}{CLOSE}")
}

/// The parts of `message` in order. A [`MessagePart::GuestBytes`] that has no
/// end mark goes to the end of `message`, so its bytes stay marked.
pub fn message_parts(message: &str) -> Vec<MessagePart<'_>> {
    let mut parts = Vec::new();
    let mut rest = message;
    while let Some((before, after)) = rest.split_once(MARKS) {
        if !before.is_empty() {
            parts.push(MessagePart::Text(before));
        }
        let opens = rest[before.len()..].starts_with(OPEN);
        let numbered = after.split_once(SHOWN);
        let count = numbered.and_then(|(count, _)| count.parse().ok());
        rest = match (numbered, count) {
            (Some((_, after)), Some(count)) if opens => {
                let (shown, after) = after.split_once(CLOSE).unwrap_or((after, ""));
                parts.push(MessagePart::GuestBytes { count, shown });
                after
            }
            // A mark of a text that this module did not make.
            _ => after,
        };
    }
    if !rest.is_empty() {
        parts.push(MessagePart::Text(rest));
    }
    parts
}

/// `message` as a reader sees it.
pub fn without_marks(message: &str) -> std::borrow::Cow<'_, str> {
    if !message.contains(MARKS) {
        return message.into();
    }
    let texts = message_parts(message).into_iter().map(|part| match part {
        MessagePart::Text(text) => text.to_string(),
        MessagePart::GuestBytes { shown, .. } => shown.replace(MARKS, ""),
    });
    texts.collect::<String>().into()
}

/// Adds `byte` to `line`: printable ASCII and a tab as they are, and any
/// other byte as `\x` and two hex digits. A guest byte then cannot drive
/// the terminal.
pub fn push_rendered(line: &mut String, byte: u8) {
    match byte {
        b'\t' | b' '..=b'~' => line.push(char::from(byte)),
        _ => line.push_str(&format!("\\x{byte:02x}")),
    }
}

#[cfg(test)]
#[path = "tests/shown_bytes_tests.rs"]
mod tests;

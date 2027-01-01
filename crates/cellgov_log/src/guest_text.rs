//! Splits the text of the guest into the lines of `timeline.log`.

use std::collections::BTreeMap;
use std::fmt;

use crate::record::one_line;

/// Who writes a text of the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TextSource {
    /// LV2.
    Kernel,
    /// A process of the guest.
    Game {
        /// The id of the process, or `None` if CellGov cannot confirm it.
        process: Option<u32>,
        /// The channel of the text.
        channel: u32,
    },
}

impl fmt::Display for TextSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kernel => f.write_str("kernel"),
            Self::Game {
                process: Some(id), ..
            } => write!(f, "game, process 0x{id:x}"),
            Self::Game { process: None, .. } => f.write_str("game, process unknown"),
        }
    }
}

/// The most bytes of the lines with no end. The guest picks its channels and
/// the length of its lines, so they could otherwise fill the host's memory.
const OPEN_BYTES: usize = 64 << 10;

/// The line of each source that has no end yet.
#[derive(Debug, Default)]
pub(crate) struct OpenLines {
    lines: BTreeMap<TextSource, Vec<u8>>,
    /// The number of bytes in `lines`.
    bytes: usize,
}

impl OpenLines {
    /// Adds the next `bytes` of `source`, and returns each line that they
    /// complete. Past [`OPEN_BYTES`], it returns the lines with no end too.
    pub(crate) fn add(&mut self, source: TextSource, bytes: &[u8]) -> Vec<(TextSource, String)> {
        let mut whole = Vec::new();
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            let line = self.lines.entry(source).or_default();
            if let Some(end) = part.strip_suffix(b"\n") {
                self.bytes -= line.len();
                line.extend(end);
                whole.push((source, shown(line)));
                self.lines.remove(&source);
            } else {
                self.bytes += part.len();
                line.extend(part);
            }
        }
        if self.bytes > OPEN_BYTES {
            whole.extend(self.take());
        }
        whole
    }

    /// Takes each line that has no end.
    pub(crate) fn take(&mut self) -> Vec<(TextSource, String)> {
        self.bytes = 0;
        let lines = std::mem::take(&mut self.lines).into_iter();
        lines.map(|(source, line)| (source, shown(&line))).collect()
    }
}

/// `line` as text, without the carriage return of its end. A byte that is not
/// UTF-8 is `\x` and two hex digits.
fn shown(line: &[u8]) -> String {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let mut out = String::with_capacity(line.len());
    for chunk in line.utf8_chunks() {
        out.push_str(&one_line(chunk.valid()));
        for byte in chunk.invalid() {
            out.push_str(&format!("\\x{byte:02x}"));
        }
    }
    out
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
#[path = "tests/guest_text_tests.rs"]
mod tests;

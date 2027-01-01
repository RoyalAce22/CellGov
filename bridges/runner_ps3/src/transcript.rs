//! Records requests, replies and decisions after masking console identifiers and addresses.
//! Each line starts with `#`, a sequence number padded to four digits, and
//! a marker (`>` request, `<` reply, `=` decision).

use std::path::Path;

use cellgov_log::redact::{redact, redact_with_host};
use cellgov_observation::hardware_capture::TRANSCRIPT_FILE;

/// One run's lines, numbered from 1 in the order they arrive.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Transcript {
    lines: Vec<String>,
    host: Option<String>,
}

impl Transcript {
    /// An empty transcript.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty transcript that also masks `host`, the name or address
    /// the runner reaches the console by.
    pub fn for_host(host: &str) -> Self {
        let host = host.trim();
        Self {
            lines: Vec::new(),
            host: (!host.is_empty()).then(|| host.to_string()),
        }
    }

    /// Something the runner sent.
    pub fn request(&mut self, text: impl AsRef<str>) {
        self.push('>', text.as_ref());
    }

    /// Something the console answered.
    pub fn reply(&mut self, text: impl AsRef<str>) {
        self.push('<', text.as_ref());
    }

    /// Something the runner decided.
    pub fn decision(&mut self, text: impl AsRef<str>) {
        self.push('=', text.as_ref());
    }

    fn push(&mut self, marker: char, text: &str) {
        let number = self.lines.len() + 1;
        let flat: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let masked = match &self.host {
            Some(host) => redact_with_host(&flat, host),
            None => redact(&flat),
        };
        self.lines.push(format!("#{number:04} {marker} {masked}"));
    }

    /// The stored lines.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The lines as the file holds them, one per line.
    pub fn render(&self) -> String {
        let mut text = self.lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        text
    }

    /// Write the transcript into `dir`.
    ///
    /// # Errors
    ///
    /// The write's I/O error.
    pub fn write(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::write(dir.join(TRANSCRIPT_FILE), self.render())
    }
}

#[cfg(test)]
#[path = "tests/transcript_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/transcript_host_tests.rs"]
mod host_tests;

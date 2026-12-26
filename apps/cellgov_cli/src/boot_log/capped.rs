//! Log files with a size cap.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

/// The most bytes of one log file, so that a guest that prints in a loop
/// cannot fill the disk. A cut [`Report`] also gets two marker lines and its
/// last lines.
pub(super) const FILE_BYTES: u64 = 64 << 20;

/// The most bytes of the last lines that a cut [`Report`] still gets at its
/// end, with their line ends.
pub(super) const TAIL_BYTES: usize = 64 << 10;

/// What a write did.
#[derive(Debug)]
pub(super) enum Wrote {
    All,
    /// The file took the bytes up to its cap. Later writes give
    /// [`Self::Nothing`].
    Cut,
    /// The host refused the bytes. Later writes give [`Self::Nothing`].
    Refused(io::Error),
    Nothing,
}

/// A file that takes bytes up to a cap. It is unbuffered, so a killed boot
/// leaves the bytes so far.
#[derive(Debug)]
pub(super) struct CappedFile {
    file: File,
    left: u64,
    ended: bool,
}

impl CappedFile {
    /// Creates the file at `path`, which must not exist.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses the file.
    pub(super) fn create(path: &Path, cap: u64) -> io::Result<Self> {
        Ok(Self {
            file: File::create_new(path)?,
            left: cap,
            ended: false,
        })
    }

    pub(super) fn write(&mut self, bytes: &[u8]) -> Wrote {
        if self.ended {
            return Wrote::Nothing;
        }
        let fits = usize::try_from(self.left).map_or(bytes.len(), |left| left.min(bytes.len()));
        self.left -= fits as u64;
        let cut = fits < bytes.len();
        self.ended = cut;
        match self.file.write_all(&bytes[..fits]) {
            Err(error) => {
                self.ended = true;
                Wrote::Refused(error)
            }
            Ok(()) if cut => Wrote::Cut,
            Ok(()) => Wrote::All,
        }
    }
}

/// The command's own lines. Past the cap, it keeps the last lines in memory,
/// because the end of a boot says how the boot stopped.
#[derive(Debug)]
pub(super) struct Report {
    file: CappedFile,
    cap: u64,
    /// The lines from the cut one on, or `None` while the file takes lines.
    tail: Option<Tail>,
}

#[derive(Debug, Default)]
struct Tail {
    lines: VecDeque<String>,
    bytes: usize,
    /// How many lines left `lines` for newer ones.
    missing: u64,
}

impl Report {
    /// Creates the file at `path`, which must not exist.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses the file.
    pub(super) fn create(path: &Path, cap: u64) -> io::Result<Self> {
        Ok(Self {
            file: CappedFile::create(path, cap)?,
            cap,
            tail: None,
        })
    }

    /// Adds `text` as a line.
    ///
    /// # Errors
    ///
    /// Returns the host's error one time, if it refuses the line.
    pub(super) fn line(&mut self, text: &str) -> io::Result<()> {
        if let Some(tail) = &mut self.tail {
            tail.push(text);
            return Ok(());
        }
        match self.file.write(format!("{text}\n").as_bytes()) {
            Wrote::All | Wrote::Nothing => Ok(()),
            Wrote::Refused(error) => Err(error),
            Wrote::Cut => {
                self.tail.insert(Tail::default()).push(text);
                let cap = self.cap;
                self.file.file.write_all(
                    format!("\n-- cut: this file holds the first {cap} bytes of the lines --\n")
                        .as_bytes(),
                )
            }
        }
    }

    /// Ends a cut file with the last lines.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses them.
    pub(super) fn end(&mut self) -> io::Result<()> {
        let Some(tail) = self.tail.take() else {
            return Ok(());
        };
        let mut text = format!("-- {} lines are missing here --\n", tail.missing);
        for line in &tail.lines {
            text.push_str(line);
            text.push('\n');
        }
        self.file.file.write_all(text.as_bytes())
    }
}

impl Tail {
    fn push(&mut self, text: &str) {
        // The line end counts too, so that empty lines have a bound.
        self.bytes += text.len() + 1;
        self.lines.push_back(text.to_string());
        while self.bytes > TAIL_BYTES {
            let Some(old) = self.lines.pop_front() else {
                break;
            };
            self.bytes -= old.len() + 1;
            self.missing += 1;
        }
    }
}

#[cfg(test)]
#[path = "tests/capped_tests.rs"]
mod tests;

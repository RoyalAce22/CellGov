//! Log files with a size cap.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use super::record::{one_line, record, Level};

/// The most bytes of one log file, so that a guest that prints in a loop
/// cannot fill the disk. A cut [`Report`] also gets two records about the cut
/// and its last records.
pub(super) const FILE_BYTES: u64 = 64 << 20;

/// The most bytes of the last records that a cut [`Report`] still gets at its
/// end.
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

/// The command's own messages, after a head. Past the cap, it keeps the last
/// records in memory, because the end of a boot says how the boot stopped.
#[derive(Debug)]
pub(super) struct Report {
    file: CappedFile,
    cap: u64,
    /// The records from the first one past the cap on, or `None` while the file
    /// takes records.
    tail: Option<Tail>,
}

#[derive(Debug, Default)]
struct Tail {
    records: VecDeque<(Duration, String)>,
    bytes: usize,
    /// How many records left `records` for newer ones.
    missing: u64,
    /// The time of the last one that left.
    missing_until: Duration,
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

    /// Adds `text` as a line of the head, with no columns.
    ///
    /// # Errors
    ///
    /// Returns the host's error one time, if it refuses the line.
    pub(super) fn head(&mut self, text: &str) -> io::Result<()> {
        self.take(Duration::ZERO, format!("{}\n", one_line(text)))
    }

    /// Adds the record of the message `text`, written `at` this time after the
    /// start of the run.
    ///
    /// # Errors
    ///
    /// Returns the host's error one time, if it refuses the record.
    pub(super) fn message(&mut self, at: Duration, level: Level, text: &str) -> io::Result<()> {
        self.take(at, record(at, level, text))
    }

    /// Writes `text`, or cuts the file before it if it does not fit.
    fn take(&mut self, at: Duration, text: String) -> io::Result<()> {
        if let Some(tail) = &mut self.tail {
            tail.push(at, text);
            return Ok(());
        }
        if !self.file.ended && text.len() as u64 > self.file.left {
            let notice = format!("boot log: cut: this file has a limit of {} bytes", self.cap);
            let notice = record(at, Level::Warn, &notice);
            if let Err(error) = self.file.file.write_all(notice.as_bytes()) {
                // With a tail, `end` would write to the refused file again.
                self.file.ended = true;
                return Err(error);
            }
            self.tail.insert(Tail::default()).push(at, text);
            return Ok(());
        }
        match self.file.write(text.as_bytes()) {
            Wrote::All | Wrote::Cut | Wrote::Nothing => Ok(()),
            Wrote::Refused(error) => Err(error),
        }
    }

    /// Ends a cut file with the last records.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses them.
    pub(super) fn end(&mut self) -> io::Result<()> {
        let Some(tail) = self.tail.take() else {
            return Ok(());
        };
        let mut text = String::new();
        if tail.missing > 0 {
            let notice = format!("boot log: cut: {} records are missing here", tail.missing);
            text = record(tail.missing_until, Level::Warn, &notice);
        }
        text.extend(tail.records.into_iter().map(|(_, record)| record));
        self.file.file.write_all(text.as_bytes())
    }
}

impl Tail {
    fn push(&mut self, at: Duration, record: String) {
        self.bytes += record.len();
        self.records.push_back((at, record));
        while self.bytes > TAIL_BYTES {
            let Some((at, old)) = self.records.pop_front() else {
                break;
            };
            self.bytes -= old.len();
            self.missing += 1;
            self.missing_until = at;
        }
    }
}

#[cfg(test)]
#[path = "tests/capped_tests.rs"]
mod tests;

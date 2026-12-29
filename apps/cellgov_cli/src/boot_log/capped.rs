//! Log files with a size cap.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use super::folder::TTY_FILE;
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
    /// The host refused the bytes, or the last part of them. Later writes give
    /// [`Self::Nothing`].
    Refused(io::Error),
    Nothing,
}

/// A file that takes bytes up to a cap. It is unbuffered, so a killed boot
/// leaves the bytes so far.
#[derive(Debug)]
pub(super) struct CappedFile<W = File> {
    file: W,
    pub(super) cap: u64,
    /// The number of bytes that the file took, and the offset of the next one.
    pub(super) taken: u64,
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
            cap,
            taken: 0,
            ended: false,
        })
    }
}

impl<W: Write> CappedFile<W> {
    fn left(&self) -> u64 {
        self.cap - self.taken
    }

    pub(super) fn write(&mut self, bytes: &[u8]) -> Wrote {
        if self.ended {
            return Wrote::Nothing;
        }
        let fits = usize::try_from(self.left()).map_or(bytes.len(), |left| left.min(bytes.len()));
        if let Err(error) = self.write_counted(&bytes[..fits]) {
            self.ended = true;
            return Wrote::Refused(error);
        }
        self.ended = fits < bytes.len();
        if self.ended {
            Wrote::Cut
        } else {
            Wrote::All
        }
    }

    /// Writes `bytes`, and adds each part that the host takes to `taken`. A
    /// host with a full disk can take a part before it refuses the rest.
    fn write_counted(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            match self.file.write(bytes) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(count) => {
                    self.taken += count as u64;
                    bytes = bytes.get(count..).unwrap_or_default();
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

/// The command's own messages, after a head. Past the cap, it keeps the last
/// records in memory, because the end of a boot says how the boot stopped.
#[derive(Debug)]
pub(super) struct Report {
    file: CappedFile,
    /// The records from the first one past the cap on, or `None` while the file
    /// takes records.
    tail: Option<Tail>,
    /// The guest's text since the last record.
    printed: Option<Printed>,
}

/// Bytes of `TTY.log` that have no record yet.
#[derive(Debug)]
struct Printed {
    /// The time of the first write.
    at: Duration,
    offset: u64,
    bytes: u64,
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
            tail: None,
            printed: None,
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
    /// start of the run. The guest's text before it gets its record first.
    ///
    /// # Errors
    ///
    /// Returns the host's error one time, if it refuses a record.
    pub(super) fn message(&mut self, at: Duration, level: Level, text: &str) -> io::Result<()> {
        let printed = self.record_printed();
        printed.and(self.take(at, record(at, level, text)))
    }

    /// Notes that `TTY.log` took `bytes` of the guest's text at `offset`, `at`
    /// this time after the start of the run.
    ///
    /// The next message or the end writes one record for all of the text since
    /// the last record, so a guest that prints in a loop does not fill the file.
    pub(super) fn guest_printed(&mut self, at: Duration, offset: u64, bytes: u64) {
        if let Some(printed) = &mut self.printed {
            printed.bytes += bytes;
        } else if bytes > 0 {
            self.printed = Some(Printed { at, offset, bytes });
        }
    }

    fn record_printed(&mut self) -> io::Result<()> {
        let Some(Printed { at, offset, bytes }) = self.printed.take() else {
            return Ok(());
        };
        let text = format!("guest: {bytes} bytes at {offset} of {TTY_FILE}");
        self.take(at, record(at, Level::Debug, &text))
    }

    /// Writes `text`, or cuts the file before it if it does not fit.
    fn take(&mut self, at: Duration, text: String) -> io::Result<()> {
        if let Some(tail) = &mut self.tail {
            tail.push(at, text);
            return Ok(());
        }
        if !self.file.ended && text.len() as u64 > self.file.left() {
            let cap = self.file.cap;
            let notice = format!("boot log: cut: this file has a limit of {cap} bytes");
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

    /// Adds the record of the guest's last text, and ends a cut file with the
    /// last records.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses them.
    pub(super) fn end(&mut self) -> io::Result<()> {
        let printed = self.record_printed();
        let Some(tail) = self.tail.take() else {
            return printed;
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

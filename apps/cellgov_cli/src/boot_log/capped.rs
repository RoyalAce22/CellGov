//! Logs with a size cap. Past the cap, a log continues in end files, and only
//! the newest of these stay.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::folder::{end_file, remove_if_there, REPORT_FILE, TTY_FILE};
use super::record::{one_line, record, Level};

/// The most bytes that the files of one log hold, so that a guest that prints
/// in a loop cannot fill the disk.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    /// The most bytes of the first file.
    pub(super) start: u64,
    /// The most bytes of each end file.
    pub(super) end: u64,
}

/// An end file of 8 MiB still opens in a common editor. It has room for about
/// a hundred thousand steps of `--trace`.
pub(super) const LIMITS: Limits = Limits {
    start: 64 << 20,
    end: 8 << 20,
};

/// How many end files a log keeps. The newest one can be almost empty, so the
/// one before it stays too.
const ENDS_KEPT: usize = 2;

/// One file of a log. It is unbuffered, so a killed boot leaves the bytes so
/// far.
#[derive(Debug)]
struct Part<W = File> {
    file: W,
    /// The number of bytes that the file took.
    taken: u64,
}

impl Part {
    /// Creates the file at `path`, which must not exist.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses the file.
    fn create(path: &Path) -> io::Result<Self> {
        Ok(Self {
            file: File::create_new(path)?,
            taken: 0,
        })
    }
}

impl<W: Write> Part<W> {
    /// Writes `bytes`, and adds each piece that the host takes to `taken`. A
    /// host with a full disk can take a piece before it refuses the rest.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses a byte.
    fn write(&mut self, mut bytes: &[u8]) -> io::Result<()> {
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

/// The bytes that a log lost between its first file and its oldest end file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Gap {
    bytes: u64,
    /// The offset in the log of the first byte of the oldest end file.
    until: u64,
}

impl Gap {
    /// The record text for the gap in the log `name`.
    pub(super) fn text(self, name: &str) -> String {
        let Self { bytes, until } = self;
        let end = end_file(name, until);
        format!("boot log: cut: {bytes} bytes are missing between {name} and {end}")
    }
}

/// A log in a first file and end files.
#[derive(Debug)]
pub(super) struct LogFile {
    run: PathBuf,
    /// The name of the first file.
    name: &'static str,
    pub(super) limits: Limits,
    /// The file that takes the next byte.
    part: Part,
    /// The number of bytes in the files before `part`, the removed ones too.
    before: u64,
    /// The number of bytes in the first file, or `None` while it takes bytes.
    start: Option<u64>,
    /// The offsets of the end files, oldest first. The last one is `part`.
    ends: VecDeque<u64>,
    /// The host refused a byte or a file, so the log takes no more.
    refused: bool,
}

impl LogFile {
    /// Creates the first file `name` in the folder `run`, which has no such
    /// file.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses the file.
    pub(super) fn create(run: &Path, name: &'static str, limits: Limits) -> io::Result<Self> {
        Ok(Self {
            run: run.to_path_buf(),
            name,
            limits,
            part: Part::create(&run.join(name))?,
            before: 0,
            start: None,
            ends: VecDeque::new(),
            refused: false,
        })
    }

    /// The number of bytes that the log took, and the offset of the next one.
    pub(super) fn taken(&self) -> u64 {
        self.before + self.part.taken
    }

    /// Whether the first file is full and the log continues in end files.
    pub(super) fn is_cut(&self) -> bool {
        self.start.is_some()
    }

    pub(super) fn gap(&self) -> Option<Gap> {
        let (start, until) = (self.start?, *self.ends.front()?);
        (until > start).then(|| Gap {
            bytes: until - start,
            until,
        })
    }

    /// Writes `bytes` across as many files as they need.
    ///
    /// # Errors
    ///
    /// Returns the host's error one time, if it refuses a byte or a file.
    pub(super) fn write(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() && !self.refused {
            if self.left() == 0 {
                self.next_part()?;
            }
            let fits = usize::try_from(self.left()).map_or(bytes.len(), |n| n.min(bytes.len()));
            let (now, later) = bytes.split_at(fits);
            self.write_here(now)?;
            bytes = later;
        }
        Ok(())
    }

    fn left(&self) -> u64 {
        let limit = match self.start {
            None => self.limits.start,
            Some(_) => self.limits.end,
        };
        limit.saturating_sub(self.part.taken)
    }

    /// Writes `bytes` to the file that takes the next byte, also past its
    /// limit.
    fn write_here(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.refused {
            return Ok(());
        }
        let written = self.part.write(bytes);
        self.refused = written.is_err();
        written
    }

    /// Continues in a new end file. It removes the oldest one first, so there
    /// are never more than [`ENDS_KEPT`].
    fn next_part(&mut self) -> io::Result<()> {
        if self.refused {
            return Ok(());
        }
        let offset = self.taken();
        let created = self.remove_oldest_end().and_then(|()| {
            let path = self.run.join(end_file(self.name, offset));
            Part::create(&path)
        });
        self.refused = created.is_err();
        self.part = created?;
        self.before = offset;
        self.start.get_or_insert(offset);
        self.ends.push_back(offset);
        Ok(())
    }

    fn remove_oldest_end(&mut self) -> io::Result<()> {
        if self.ends.len() < ENDS_KEPT {
            return Ok(());
        }
        if let Some(oldest) = self.ends.front() {
            remove_if_there(&self.run.join(end_file(self.name, *oldest)))?;
            self.ends.pop_front();
        }
        Ok(())
    }
}

/// The command's own messages, after a head. A record is never in two files.
#[derive(Debug)]
pub(super) struct Report {
    pub(super) file: LogFile,
    /// The guest's text since the last record.
    printed: Option<Printed>,
}

/// Bytes of the guest's text that have no record yet.
#[derive(Debug)]
struct Printed {
    /// The time of the first write.
    at: Duration,
    offset: u64,
    bytes: u64,
}

/// The message of the record that counts a part of the guest's text.
fn count_message(bytes: u64, offset: u64) -> String {
    format!("guest: {bytes} bytes at {offset} of {TTY_FILE}")
}

/// The end offset of the guest's text that `message` counts, or `None` if
/// [`count_message`] did not make `message`.
pub(super) fn counted_end(message: &str) -> Option<u64> {
    let counted = message.strip_prefix("guest: ")?;
    let (bytes, offset) = counted.split_once(" bytes at ")?;
    let offset = offset.strip_suffix(TTY_FILE)?.strip_suffix(" of ")?;
    let (bytes, offset): (u64, u64) = (bytes.parse().ok()?, offset.parse().ok()?);
    bytes.checked_add(offset)
}

impl Report {
    /// Creates the first file in the folder `run`, which has no such file.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses the file.
    pub(super) fn create(run: &Path, limits: Limits) -> io::Result<Self> {
        Ok(Self {
            file: LogFile::create(run, REPORT_FILE, limits)?,
            printed: None,
        })
    }

    /// Adds `text` as a line of the head, with no columns.
    ///
    /// # Errors
    ///
    /// Returns the host's error one time, if it refuses the line.
    pub(super) fn head(&mut self, text: &str) -> io::Result<()> {
        self.take(Duration::ZERO, &format!("{}\n", one_line(text)))
    }

    /// Adds the record of the message `text`, written `at` this time after the
    /// start of the run. The guest's text before it gets its record first.
    ///
    /// # Errors
    ///
    /// Returns the host's error one time, if it refuses a record.
    pub(super) fn message(&mut self, at: Duration, level: Level, text: &str) -> io::Result<()> {
        let printed = self.record_printed();
        printed.and(self.take(at, &record(at, level, text)))
    }

    /// Notes that the log of the guest took `bytes` of its text at `offset`,
    /// `at` this time after the start of the run.
    ///
    /// The next message writes one record for all of the text since the last
    /// record, so a guest that prints in a loop does not fill the file.
    pub(super) fn guest_printed(&mut self, at: Duration, offset: u64, bytes: u64) {
        if let Some(printed) = &mut self.printed {
            printed.bytes += bytes;
        } else if bytes > 0 {
            self.printed = Some(Printed { at, offset, bytes });
        }
    }

    /// Adds the record of the guest's text since the last record, if there is
    /// such text.
    fn record_printed(&mut self) -> io::Result<()> {
        let Some(Printed { at, offset, bytes }) = self.printed.take() else {
            return Ok(());
        };
        let text = count_message(bytes, offset);
        self.take(at, &record(at, Level::Debug, &text))
    }

    /// Writes `text` to the first file or to an end file that has room for all
    /// of it. A text longer than an end file makes its file longer.
    fn take(&mut self, at: Duration, text: &str) -> io::Result<()> {
        if text.len() as u64 > self.file.left() {
            if !self.file.is_cut() {
                let notice = format!(
                    "boot log: cut: this file has a limit of {} bytes, and the end files have the \
                     next records",
                    self.file.limits.start
                );
                let notice = record(at, Level::Warn, &notice);
                self.file.write_here(notice.as_bytes())?;
            }
            self.file.next_part()?;
            if let Some(gap) = self.file.gap() {
                let notice = record(at, Level::Warn, &gap.text(REPORT_FILE));
                self.file.write_here(notice.as_bytes())?;
            }
        }
        self.file.write_here(text.as_bytes())
    }
}

#[cfg(test)]
#[path = "tests/capped_tests.rs"]
mod tests;

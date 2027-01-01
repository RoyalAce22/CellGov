//! Logs with a size cap. Past the cap, a log continues in end files, and only
//! the newest of these stay.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::folder::{end_file, remove_if_there, DEBUG_FILE, REPORT_FILE, TTY_FILE};
use crate::lines::refusal;
use crate::record::{further_lines, one_line, record};
use crate::Level;

/// The most bytes that the files of one log hold, so that a guest that prints
/// in a loop cannot fill the disk.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// The most bytes of the first file.
    pub(crate) start: u64,
    /// The most bytes of each end file.
    pub(crate) end: u64,
}

/// An end file of 8 MiB still opens in a common editor. It has room for about
/// a hundred thousand steps of `--trace`.
pub(crate) const LIMITS: Limits = Limits {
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
pub(crate) struct Gap {
    bytes: u64,
    /// The offset in the log of the first byte of the oldest end file.
    until: u64,
}

impl Gap {
    /// The record text for the gap in the log `name`.
    pub(crate) fn text(self, name: &str) -> String {
        let Self { bytes, until } = self;
        let end = end_file(name, until);
        format!("boot log: cut: {bytes} bytes missing between {name} and {end}")
    }
}

/// The text of the record that the first file of the log `name` is full, with
/// its `limit`. A record is whole, so the file can end before or after the
/// limit.
pub(crate) fn cut_text(name: &str, limit: u64) -> String {
    format!("boot log: cut: {name}, limit {limit} bytes")
}

/// A log in a first file and end files.
#[derive(Debug)]
pub(crate) struct LogFile {
    run: PathBuf,
    /// The name of the first file.
    name: &'static str,
    pub(crate) limits: Limits,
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
    pub(crate) fn create(run: &Path, name: &'static str, limits: Limits) -> io::Result<Self> {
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
    pub(crate) fn taken(&self) -> u64 {
        self.before + self.part.taken
    }

    /// Whether the first file is full and the log continues in end files.
    pub(crate) fn is_cut(&self) -> bool {
        self.start.is_some()
    }

    pub(crate) fn gap(&self) -> Option<Gap> {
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
    pub(crate) fn write(&mut self, mut bytes: &[u8]) -> io::Result<()> {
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

/// The command's own messages, after a head, in two logs. A record is never in
/// two files of one log.
#[derive(Debug)]
pub(crate) struct Report {
    /// Each message.
    pub(crate) file: LogFile,
    /// The first line of each message at [`Level::Info`] and above.
    pub(crate) brief: LogFile,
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
pub(crate) fn counted_end(message: &str) -> Option<u64> {
    let counted = message.strip_prefix("guest: ")?;
    let (bytes, offset) = counted.split_once(" bytes at ")?;
    let offset = offset.strip_suffix(TTY_FILE)?.strip_suffix(" of ")?;
    let (bytes, offset): (u64, u64) = (bytes.parse().ok()?, offset.parse().ok()?);
    bytes.checked_add(offset)
}

impl Report {
    /// Creates the first file of both logs in the folder `run`, which has no
    /// such file.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses a file.
    pub(crate) fn create(run: &Path, limits: Limits) -> io::Result<Self> {
        Ok(Self {
            file: LogFile::create(run, DEBUG_FILE, limits)?,
            brief: LogFile::create(run, REPORT_FILE, limits)?,
            printed: None,
        })
    }

    /// Adds `text` as a line of the head, with no columns.
    ///
    /// # Errors
    ///
    /// Returns the host's error one time for each log, if it refuses the line.
    /// The error names the log.
    pub(crate) fn head(&mut self, text: &str) -> io::Result<()> {
        let line = format!("{}\n", one_line(text));
        let full = take(&mut self.file, Duration::ZERO, &line);
        both(full, take(&mut self.brief, Duration::ZERO, &line))
    }

    /// Adds the record of the message `text`, written `at` this time after the
    /// start of the run. The guest's text before it gets its record first.
    ///
    /// The lines of `calls`, the history of the run, end the record in both logs.
    ///
    /// The lines of [`REPORT_FILE`] can point to [`DEBUG_FILE`], so it gets a
    /// warning if the host refuses that log.
    ///
    /// # Errors
    ///
    /// Returns the host's error one time for each log, if it refuses a record.
    /// The error names the log.
    pub(crate) fn message(
        &mut self,
        at: Duration,
        level: Level,
        text: &str,
        calls: Option<&str>,
    ) -> io::Result<()> {
        let printed = self.record_printed();
        let own = record(at, level, text);
        let calls = calls.map(further_lines).unwrap_or_default();
        let text = format!("{own}{calls}");
        let full = both(printed, take(&mut self.file, at, &text));
        let warned = match &full {
            Err(error) => {
                let warning = record(at, Level::Warn, &refusal(error));
                take(&mut self.brief, at, &warning)
            }
            Ok(()) => Ok(()),
        };
        let brief = match level {
            Level::Fatal | Level::Error | Level::Warn | Level::Info => {
                let brief = first_line(&own) + calls.as_str();
                take(&mut self.brief, at, &brief)
            }
            Level::Debug | Level::Trace => Ok(()),
        };
        both(full, both(warned, brief))
    }

    /// Notes that the log of the guest took `bytes` of its text at `offset`,
    /// `at` this time after the start of the run.
    ///
    /// The next message writes one record for all of the text since the last
    /// record, so a guest that prints in a loop does not fill the file.
    pub(crate) fn guest_printed(&mut self, at: Duration, offset: u64, bytes: u64) {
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
        take(&mut self.file, at, &record(at, Level::Debug, &text))
    }
}

/// The first line of `record`, with the number of the lines that only
/// [`DEBUG_FILE`] has.
fn first_line(record: &str) -> Cow<'_, str> {
    let mut lines = record.lines();
    let first = lines.next().unwrap_or_default();
    match lines.count() {
        0 => record.into(),
        1 => format!("{first} (1 more line in {DEBUG_FILE})\n").into(),
        more => format!("{first} ({more} more lines in {DEBUG_FILE})\n").into(),
    }
}

/// The errors of two writes as one, so that no refusal of a log is lost.
pub(crate) fn both(first: io::Result<()>, second: io::Result<()>) -> io::Result<()> {
    match (first, second) {
        (Err(first), Err(second)) => {
            let kind = first.kind();
            Err(io::Error::new(kind, format!("{first}; {second}")))
        }
        (first, second) => first.and(second),
    }
}

/// Writes `text` to the first file of `log` or to an end file that has room for
/// all of it. A text longer than an end file makes its file longer.
///
/// # Errors
///
/// Returns the host's error one time, with the name of the log.
fn take(log: &mut LogFile, at: Duration, text: &str) -> io::Result<()> {
    let name = log.name;
    take_whole(log, at, text)
        .map_err(|error| io::Error::new(error.kind(), format!("{name}: {error}")))
}

fn take_whole(log: &mut LogFile, at: Duration, text: &str) -> io::Result<()> {
    if text.len() as u64 > log.left() {
        if !log.is_cut() {
            let notice = record(at, Level::Warn, &cut_text(log.name, log.limits.start));
            log.write_here(notice.as_bytes())?;
        }
        log.next_part()?;
        if let Some(gap) = log.gap() {
            let notice = record(at, Level::Warn, &gap.text(log.name));
            log.write_here(notice.as_bytes())?;
        }
    }
    log.write_here(text.as_bytes())
}

#[cfg(test)]
#[path = "tests/capped_tests.rs"]
mod tests;

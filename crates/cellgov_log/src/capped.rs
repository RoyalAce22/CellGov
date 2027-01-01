//! Logs with a size cap. Past the cap, a log continues in end files, and only
//! the newest of these stay.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Seek as _, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::folder::{end_file, remove_if_there};
use crate::record::record;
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

/// One file of a log. It has no buffer, so a killed boot leaves each written
/// byte in the file.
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

/// The bytes that a log dropped between its first file and its oldest end file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Gap {
    /// The offset in the log of the first dropped byte, which is the size of
    /// the first file.
    at: u64,
    bytes: u64,
}

impl Gap {
    /// The marker for the gap in the log `name`.
    pub(crate) fn text(self, name: &str) -> String {
        let Self { at, bytes } = self;
        format!("boot log: cut: {bytes} bytes dropped at {at} of {name}")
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
    pub(crate) name: &'static str,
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
            at: start,
            bytes: until - start,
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

    /// Writes the lines `text` to the first file or to an end file that has room
    /// for all of them. A text longer than an end file makes its file longer.
    ///
    /// If the log `warns`, the first file ends with a record of the cut. Each end
    /// file after dropped bytes starts with the marker of the gap. `step` is the
    /// step of these records.
    ///
    /// # Errors
    ///
    /// Returns the host's error one time, if it refuses a byte or a file.
    pub(crate) fn write_whole(&mut self, step: u64, text: &str, warns: bool) -> io::Result<()> {
        let warning = |text: &str| record(Some(step), Level::Warn, text);
        if text.len() as u64 > self.left() {
            if warns && !self.is_cut() {
                let notice = warning(&cut_text(self.name, self.limits.start));
                self.write_here(notice.as_bytes())?;
            }
            self.next_part()?;
            if let Some(gap) = self.gap() {
                let notice = warning(&gap.text(self.name));
                self.write_here(notice.as_bytes())?;
            }
        }
        self.write_here(text.as_bytes())
    }

    /// Writes `bytes` over the ones at `offset` of the first file.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses the file or a byte.
    pub(crate) fn overwrite(&self, offset: u64, bytes: &[u8]) -> io::Result<()> {
        if self.refused {
            return Ok(());
        }
        let mut file = File::options().write(true).open(self.run.join(self.name))?;
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(bytes)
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

#[cfg(test)]
#[path = "tests/capped_tests.rs"]
mod tests;

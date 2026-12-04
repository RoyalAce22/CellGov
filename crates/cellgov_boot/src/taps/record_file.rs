//! The capture file a watch appends its records to.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

/// A capture file that a watch appends records to.
///
/// [`Self::append`] flushes each record, so a run that stops mid-way
/// leaves the file readable up to its last whole record. The first
/// write that fails ends the capture, and the file holds that failure
/// until [`Self::take_failure`] takes it. A failed write can leave part
/// of a record in the file. A reader walks the records from the header,
/// so every later record would then sit at the wrong offset.
pub struct RecordFile<W: Write> {
    out: W,
    failed: bool,
    failure: Option<std::io::Error>,
}

impl RecordFile<BufWriter<File>> {
    /// Create the file at `path` and write `header` to it.
    ///
    /// # Errors
    ///
    /// The host refuses the create or the header write.
    pub fn create(path: &Path, header: &[u8]) -> std::io::Result<Self> {
        File::create(path).and_then(|file| Self::over(BufWriter::new(file), header))
    }
}

impl<W: Write> RecordFile<W> {
    /// Write `header` to `out` and append records after it.
    ///
    /// # Errors
    ///
    /// `out` refuses the header.
    pub fn over(mut out: W, header: &[u8]) -> std::io::Result<Self> {
        out.write_all(header)?;
        out.flush()?;
        Ok(Self {
            out,
            failed: false,
            failure: None,
        })
    }

    /// Append one whole record; after the first failed write, do nothing.
    ///
    /// The file keeps the error of the write that ends the capture for
    /// [`Self::take_failure`].
    pub fn append(&mut self, record: &[u8]) {
        if self.failed {
            return;
        }
        if let Err(e) = self.out.write_all(record).and_then(|()| self.out.flush()) {
            self.failed = true;
            self.failure = Some(e);
        }
    }

    /// The error of the write that ended the capture, once.
    pub fn take_failure(&mut self) -> Option<std::io::Error> {
        self.failure.take()
    }

    /// The writer the records went to.
    #[cfg(test)]
    pub(crate) fn into_inner(self) -> W {
        self.out
    }
}

#[cfg(test)]
#[path = "tests/record_file_tests.rs"]
mod tests;

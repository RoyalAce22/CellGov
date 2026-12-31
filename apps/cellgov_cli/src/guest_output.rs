//! Shows the text that the guest prints during a boot, and saves its bytes.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use cellgov_boot::GuestStream;

use crate::boot_log::TtyLog;
use crate::cli::parse::GuestOutputArgs;

/// Marks each shown line as the guest's.
const PREFIX: &str = "guest: ";

/// A longer line continues on the next one, so an endless line cannot fill
/// the host's memory.
const LINE_CHARS: usize = 1024;

/// At this many open lines, all of them show before another stream opens one.
/// The guest picks the channel numbers, so lines without an end could
/// otherwise fill the host's memory.
const OPEN_LINES: usize = 256;

/// The `--guest-output` file does not hold the guest's bytes.
#[derive(Debug, thiserror::Error)]
pub(crate) enum GuestOutputError {
    /// The host did not create the file, or did not take some bytes.
    #[error("guest-output: write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// The command also reads or writes the file.
    #[error("guest-output: {} is already in use for {role}", path.display())]
    SharedFile { path: PathBuf, role: &'static str },
}

/// The file that `path` names, or its absolute path if there is no file yet.
fn resolved(path: &Path) -> PathBuf {
    std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

fn refuse_shared(path: &Path, others: &[(&'static str, PathBuf)]) -> Result<(), GuestOutputError> {
    let raw = resolved(path);
    match others.iter().find(|(_, other)| resolved(other) == raw) {
        Some(&(role, _)) => Err(GuestOutputError::SharedFile {
            path: path.to_path_buf(),
            role,
        }),
        None => Ok(()),
    }
}

/// One place that takes the guest's text.
pub(crate) trait GuestReceiver {
    /// Takes the next `bytes` of `stream`.
    fn write(&mut self, stream: GuestStream, bytes: &[u8]);

    /// Completes what the writes left open. A second call adds nothing.
    ///
    /// # Errors
    ///
    /// Returns [`GuestOutputError`] if the receiver did not take some bytes.
    fn finish(&mut self) -> Result<(), GuestOutputError>;
}

/// Gives the guest's text of one boot to each receiver.
///
/// The receivers finish at [`Self::finish`], and again when this drops. The
/// text is host output: nothing reads it back.
pub(crate) struct GuestOutput {
    receivers: RefCell<Vec<Box<dyn GuestReceiver>>>,
    later_log: RefCell<Option<OpenLog>>,
}

/// Opens the log of a boot that is not certain yet.
type OpenLog = Box<dyn FnOnce() -> Option<TtyLog>>;

impl GuestOutput {
    /// Applies `args` and the global `--quiet`. Creates the raw file, or
    /// empties the one that is there. `others` holds the role and the path of
    /// each other file that the command names.
    ///
    /// # Errors
    ///
    /// - Returns [`GuestOutputError::SharedFile`] if the raw file is one of
    ///   `others`. That file keeps its bytes.
    /// - Returns [`GuestOutputError::Write`] if the host does not create the
    ///   raw file.
    pub(crate) fn open(
        args: &GuestOutputArgs,
        quiet: bool,
        others: &[(&'static str, PathBuf)],
    ) -> Result<Self, GuestOutputError> {
        Self::open_on(host_stderr, args, quiet, others)
    }

    /// The output of [`Self::open`], with `terminal` in place of stderr.
    fn open_on<W: Write + 'static>(
        terminal: impl Fn() -> W,
        args: &GuestOutputArgs,
        quiet: bool,
        others: &[(&'static str, PathBuf)],
    ) -> Result<Self, GuestOutputError> {
        let mut receivers: Vec<Box<dyn GuestReceiver>> = Vec::new();
        if !quiet && !args.no_guest_output {
            receivers.push(Box::new(ShownText::new(terminal())));
        }
        if let Some(path) = &args.guest_output {
            refuse_shared(path, others)?;
            let raw = RawFile::create(path.clone(), terminal())?;
            // Two spellings of a new file resolve to one path only now.
            refuse_shared(path, others)?;
            receivers.push(Box::new(raw));
        }
        Ok(Self::to(receivers))
    }

    /// Shows the text on stderr and saves nothing.
    pub(crate) fn shown() -> Self {
        Self::to(vec![Box::new(ShownText::new(host_stderr()))])
    }

    /// Drops the text.
    pub(crate) fn muted() -> Self {
        Self::to(Vec::new())
    }

    /// Gives the text to `log` too.
    pub(crate) fn with_log(self, log: Option<TtyLog>) -> Self {
        self.add_log(log);
        self
    }

    /// Puts `log` before the other receivers. A receiver that warns about a
    /// text then finds the text in the log already.
    fn add_log(&self, log: Option<TtyLog>) {
        if let Some(log) = log {
            self.receivers.borrow_mut().insert(0, Box::new(log));
        }
    }

    /// Keeps `open` until [`Self::start_log`], for a command that can still
    /// refuse its boot.
    pub(crate) fn with_later_log(self, open: impl FnOnce() -> Option<TtyLog> + 'static) -> Self {
        *self.later_log.borrow_mut() = Some(Box::new(open));
        self
    }

    /// Opens the log of [`Self::with_later_log`], which gets the text from
    /// here on. Does nothing if there is none, and on a second call.
    pub(crate) fn start_log(&self) {
        let open = self.later_log.take();
        self.add_log(open.and_then(|open| open()));
    }

    /// Gives the text to `receivers`.
    pub(crate) fn to(receivers: Vec<Box<dyn GuestReceiver>>) -> Self {
        Self {
            receivers: RefCell::new(receivers),
            later_log: RefCell::new(None),
        }
    }

    /// Gives the next `bytes` of `stream` to each receiver.
    pub(crate) fn write(&self, stream: GuestStream, bytes: &[u8]) {
        for receiver in self.receivers.borrow_mut().iter_mut() {
            receiver.write(stream, bytes);
        }
    }

    /// Finishes every receiver.
    ///
    /// # Errors
    ///
    /// Returns the first [`GuestOutputError`] of the receivers.
    pub(crate) fn finish(&self) -> Result<(), GuestOutputError> {
        let mut first = Ok(());
        for receiver in self.receivers.borrow_mut().iter_mut() {
            // A refusal of one receiver must not keep the others open.
            first = first.and(receiver.finish());
        }
        first
    }
}

impl Drop for GuestOutput {
    fn drop(&mut self) {
        // The raw file gave its refusal to stderr when it occurred.
        let _ = self.finish();
    }
}

/// The one place that opens stderr for the guest's text and for the warnings
/// of the boot log.
pub(crate) fn host_stderr() -> std::io::Stderr {
    std::io::stderr()
}

/// The text as lines for a terminal.
struct ShownText<W> {
    out: W,
    /// The rendered line of each stream that has no end yet.
    open: BTreeMap<GuestStream, String>,
}

impl<W: Write> ShownText<W> {
    fn new(out: W) -> Self {
        Self {
            out,
            open: BTreeMap::new(),
        }
    }

    /// Writes one line in one call, so that no other text of the process
    /// lands inside it. A closed stderr must not stop the boot.
    fn show(&mut self, line: &str) {
        let _ = self.out.write_all(format!("{PREFIX}{line}\n").as_bytes());
    }

    fn show_open(&mut self) {
        for line in std::mem::take(&mut self.open).into_values() {
            self.show(&line);
        }
    }
}

impl<W: Write> GuestReceiver for ShownText<W> {
    fn write(&mut self, stream: GuestStream, bytes: &[u8]) {
        let mut line = self.open.remove(&stream).unwrap_or_default();
        for &byte in bytes {
            if byte == b'\n' {
                self.show(&line);
                line.clear();
                continue;
            }
            if line.len() >= LINE_CHARS {
                self.show(&line);
                line.clear();
            }
            push_rendered(&mut line, byte);
        }
        if !line.is_empty() {
            if self.open.len() >= OPEN_LINES {
                self.show_open();
            }
            self.open.insert(stream, line);
        }
    }

    fn finish(&mut self) -> Result<(), GuestOutputError> {
        self.show_open();
        Ok(())
    }
}

/// Adds `byte` to `line`: printable ASCII and a tab as they are, and any
/// other byte as `\x` and two hex digits. A guest byte then cannot drive
/// the terminal.
pub(crate) fn push_rendered(line: &mut String, byte: u8) {
    match byte {
        b'\t' | b' '..=b'~' => line.push(char::from(byte)),
        _ => line.push_str(&format!("\\x{byte:02x}")),
    }
}

/// The bytes of every stream, unchanged, in the order of the writes.
struct RawFile<W> {
    path: PathBuf,
    /// Unbuffered, so an interrupted boot keeps the bytes so far.
    file: File,
    /// Gets a refusal when it occurs. A boot that ends at another error
    /// reports only that error, and the file would look whole.
    notice: W,
    refused: Option<GuestOutputError>,
}

impl<W> RawFile<W> {
    fn create(path: PathBuf, notice: W) -> Result<Self, GuestOutputError> {
        match File::create(&path) {
            Ok(file) => Ok(Self {
                path,
                file,
                notice,
                refused: None,
            }),
            Err(source) => Err(GuestOutputError::Write { path, source }),
        }
    }
}

impl<W: Write> GuestReceiver for RawFile<W> {
    /// Takes no more bytes after the file refuses some.
    fn write(&mut self, _stream: GuestStream, bytes: &[u8]) {
        if self.refused.is_some() {
            return;
        }
        if let Err(source) = self.file.write_all(bytes) {
            let path = self.path.clone();
            let error = GuestOutputError::Write { path, source };
            let notice = format!("{error}; the file is truncated from here");
            crate::boot_log::copy(crate::boot_log::Level::Warn, &notice);
            // `finish` still returns the refusal if stderr is closed.
            let _ = self.notice.write_all(format!("{notice}\n").as_bytes());
            self.refused = Some(error);
        }
    }

    fn finish(&mut self) -> Result<(), GuestOutputError> {
        self.refused.take().map_or(Ok(()), Err)
    }
}

#[cfg(test)]
#[path = "tests/guest_output_tests.rs"]
mod tests;

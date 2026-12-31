//! Where a boot's narration leaves the library.
//!
//! Nothing below this module writes to a console. A boot narrates
//! through a [`BootSink`] the caller supplies, and the caller decides
//! where each channel lands.

use cellgov_core::Runtime;
use cellgov_event::UnitId;

/// Where the guest sends text.
///
/// Two writes to one stream continue one text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GuestStream {
    /// lv1's logical console, which a booted kernel writes.
    LogicalConsole,
    /// The `sys_tty_write` calls of one unit on one channel.
    Tty {
        /// The unit that makes the calls.
        unit: UnitId,
        /// The channel from r3, or `u32::MAX` for a value past 32 bits.
        channel: u32,
    },
}

/// What a line means to the reader of a log, whatever its stream is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineLevel {
    /// Something is not right, and the boot continues.
    Warn,
    /// What a boot reports with no diagnostic option.
    Info,
    /// A detail for a person who looks for a cause.
    Debug,
}

/// Where a boot writes its narration.
///
/// Cross-module contract:
/// - Each method except [`Self::guest_text`] receives a message with
///   no terminator, and the implementation supplies one. A message can have
///   more than one line.
/// - [`Self::guest_text`] receives the guest's bytes unchanged. They can
///   end mid-line, and they can hold control bytes of a terminal.
pub trait BootSink {
    /// The boot's own account of a stage it completed.
    fn note(&self, line: &str);

    /// An anomaly the boot survived.
    fn warn(&self, line: &str);

    /// A detail for a person who looks for a cause. By default, a note.
    fn debug(&self, line: &str) {
        self.note(line);
    }

    /// One line of the trace of the steps. By default, a note.
    fn trace(&self, line: &str) {
        self.note(line);
    }

    /// A line on the stream of [`Self::note`] with its own level in a log.
    /// By default, a note.
    fn note_at(&self, _level: LineLevel, line: &str) {
        self.note(line);
    }

    /// A line on the stream of [`Self::warn`] with its own level in a log.
    /// By default, a warning.
    fn warn_at(&self, _level: LineLevel, line: &str) {
        self.warn(line);
    }

    /// The next bytes that the guest sent to `stream`.
    fn guest_text(&self, stream: GuestStream, bytes: &[u8]);
}

impl dyn BootSink + '_ {
    /// Writes `rows` below `header` as one message of [`BootSink::debug`], so
    /// that a log keeps them in one record.
    pub(crate) fn debug_block(&self, header: &str, rows: impl Iterator<Item = String>) {
        let mut text = header.to_string();
        for row in rows {
            text.push('\n');
            text.push_str(&row);
        }
        self.debug(&text);
    }
}

/// The bytes that LV2 took from `sys_tty_write` buffers since its log held
/// `logged` bytes.
pub(crate) fn tty_taken_since(rt: &Runtime, logged: usize) -> Vec<u8> {
    let log = &rt.lv2_host().observability().tty_log;
    log.get(logged..).unwrap_or_default().to_vec()
}

/// The text of a `sys_tty_write`: the bytes that LV2 took, or `buffer` for
/// a call that LV2 refused.
///
/// `buffer` is what the caller's buffer holds after the commit. The count
/// that the call stores, or a transfer of the same commit, can change it.
pub(crate) fn tty_text(taken: Vec<u8>, buffer: Vec<u8>) -> Vec<u8> {
    if taken.is_empty() {
        buffer
    } else {
        taken
    }
}

/// A [`BootSink`] that drops every channel.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullSink;

impl BootSink for NullSink {
    fn note(&self, _line: &str) {}
    fn warn(&self, _line: &str) {}
    fn guest_text(&self, _stream: GuestStream, _bytes: &[u8]) {}
}

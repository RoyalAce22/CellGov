//! Where a boot's narration leaves the library.
//!
//! Nothing below this module writes to a console. A boot narrates
//! through a [`BootSink`] the caller supplies, and the caller decides
//! where each stream lands.

use std::fmt;

use cellgov_core::Runtime;
use cellgov_diag::{Event, Level, Place, Record};
use cellgov_event::UnitId;
use cellgov_log::RecentCalls;

/// The process that wrote a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GuestProcess {
    /// The process with this id, as `sys_process_getpid` returns it.
    Id(u32),
    /// CellGov cannot confirm the process.
    Unknown,
}

impl fmt::Display for GuestProcess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(id) => write!(f, "process 0x{id:x}"),
            Self::Unknown => f.write_str("process unknown"),
        }
    }
}

/// Where the guest sends text.
///
/// Two writes to one stream continue one text. But a stream of
/// [`GuestProcess::Unknown`] can hold the texts of several processes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GuestStream {
    /// The text of a booted kernel, which writes lv1's logical console.
    LogicalConsole,
    /// The text of a program, from its `sys_tty_write` calls.
    Tty {
        /// The process that makes the calls.
        process: GuestProcess,
        /// The unit that makes the calls, or `None` on a real kernel, which
        /// moves a thread from one unit to the other.
        unit: Option<UnitId>,
        /// The channel from r3, or `u32::MAX` for a value past 32 bits.
        channel: u32,
    },
}

/// Which stream of a terminal shows a record. The level does not decide it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    /// The boot's own account.
    Notes,
    /// The warnings, and the witness lines that `boot bench` reads.
    Warnings,
    /// No stream. Only the log of the boot has the record.
    LogOnly,
    /// The warnings, but the log of the boot does not have the record. A record
    /// with a host time goes here, so that two equal boots have equal logs.
    TerminalOnly,
}

/// Where a boot writes its narration.
pub trait BootSink {
    /// Takes the next `record` of the boot, for `stream`.
    fn record(&self, stream: Stream, record: &Record);

    /// The next bytes that the guest sent to `stream`, unchanged. They can end
    /// mid-line, and they can hold control bytes of a terminal.
    fn guest_text(&self, stream: GuestStream, bytes: &[u8]);

    /// Where the boot puts its last calls and PCs, or `None` for a sink that
    /// wants none.
    fn recent_calls(&self) -> Option<&RecentCalls> {
        None
    }
}

impl dyn BootSink + '_ {
    /// Reports `event` on `stream` at `level`.
    pub(crate) fn report(&self, stream: Stream, level: Level, at: Place, event: Event) {
        self.record(stream, &Record { level, at, event });
    }

    /// Reports a failure that the run continues past.
    pub fn error(&self, at: Place, event: Event) {
        self.report(Stream::Warnings, Level::Error, at, event);
    }

    /// Reports a stubbed or assumed result.
    pub fn warn(&self, at: Place, event: Event) {
        self.report(Stream::Warnings, Level::Warn, at, event);
    }

    /// Reports a stage or a summary.
    pub fn note(&self, at: Place, event: Event) {
        self.report(Stream::Notes, Level::Info, at, event);
    }

    /// Reports a detail.
    pub fn debug(&self, at: Place, event: Event) {
        self.report(Stream::Notes, Level::Debug, at, event);
    }

    /// Reports a part of the trace of the steps.
    pub fn trace(&self, at: Place, event: Event) {
        self.report(Stream::Notes, Level::Trace, at, event);
    }
}

/// The place of an event of no thread, now.
pub fn now(rt: &Runtime) -> Place {
    Place::at_step(rt.steps_taken() as u64)
}

/// The place of an event of `unit`, now.
pub(crate) fn now_in(rt: &Runtime, unit: UnitId, pc: Option<u64>) -> Place {
    Place::of_unit(rt.steps_taken() as u64, unit, pc)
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

/// A [`BootSink`] that drops every record and every guest text.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullSink;

impl BootSink for NullSink {
    fn record(&self, _stream: Stream, _record: &Record) {}
    fn guest_text(&self, _stream: GuestStream, _bytes: &[u8]) {}
}

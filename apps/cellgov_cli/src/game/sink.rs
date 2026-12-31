//! The CLI's rendering of a boot's narration.

use std::rc::Rc;

use cellgov_boot::{BootSink, GuestStream, LineLevel};

use crate::boot_log::{err_line, out_line, warn_line, Level};
use crate::guest_output::GuestOutput;

fn log_level(level: LineLevel) -> Level {
    match level {
        LineLevel::Warn => Level::Warn,
        LineLevel::Info => Level::Info,
        LineLevel::Debug => Level::Debug,
    }
}

/// Writes a boot's stream of warnings to stderr, and its stream of notes to
/// stdout.
struct ConsoleSink {
    guest: Rc<GuestOutput>,
}

impl BootSink for ConsoleSink {
    fn note(&self, line: &str) {
        out_line(Level::Info, line);
    }

    fn warn(&self, line: &str) {
        warn_line(line);
    }

    fn debug(&self, line: &str) {
        out_line(Level::Debug, line);
    }

    fn trace(&self, line: &str) {
        out_line(Level::Trace, line);
    }

    fn note_at(&self, level: LineLevel, line: &str) {
        out_line(log_level(level), line);
    }

    fn warn_at(&self, level: LineLevel, line: &str) {
        err_line(log_level(level), line);
    }

    fn guest_text(&self, stream: GuestStream, bytes: &[u8]) {
        self.guest.write(stream, bytes);
    }
}

/// Writes a boot's narration to stderr, for a command whose stdout is a
/// report.
pub(crate) struct StderrSink {
    pub(crate) guest: GuestOutput,
}

impl BootSink for StderrSink {
    fn note(&self, line: &str) {
        err_line(Level::Info, line);
    }

    fn warn(&self, line: &str) {
        warn_line(line);
    }

    fn debug(&self, line: &str) {
        err_line(Level::Debug, line);
    }

    fn trace(&self, line: &str) {
        err_line(Level::Trace, line);
    }

    fn note_at(&self, level: LineLevel, line: &str) {
        err_line(log_level(level), line);
    }

    fn warn_at(&self, level: LineLevel, line: &str) {
        err_line(log_level(level), line);
    }

    fn guest_text(&self, stream: GuestStream, bytes: &[u8]) {
        self.guest.write(stream, bytes);
    }
}

/// Reports the first LV2 host invariant break during the boot.
///
/// The bench witness reader skips this warning because it has no `BENCH_` prefix.
pub(crate) fn warn_first_invariant_break(rt: &cellgov_core::Runtime, sink: &dyn BootSink) {
    if let Some(line) = rt.lv2_host().observability().first_invariant_break_line() {
        sink.warn(&with_detail_marked(&line));
    }
}

/// `line`, the text of an invariant break, with all after the name of its site
/// marked as guest memory.
///
/// The detail can hold a string of the guest, such as a path or an argument of
/// a program, and it does not say where the string starts and ends. The count
/// of the mark is the length of the detail.
fn with_detail_marked(line: &str) -> String {
    let (site, detail) = line.split_once(": ").unwrap_or(("", line));
    let separator = if site.is_empty() { "" } else { ": " };
    let marked = cellgov_boot::guest_bytes(detail.len() as u64, detail);
    format!("{site}{separator}{marked}")
}

/// The sink of `boot run` and `boot bench`.
pub(crate) fn console_sink(guest: Rc<GuestOutput>) -> Rc<dyn BootSink> {
    Rc::new(ConsoleSink { guest })
}

#[cfg(test)]
#[path = "tests/sink_tests.rs"]
mod tests;

//! The CLI's rendering of a boot's narration.

use std::rc::Rc;

use cellgov_boot::{BootSink, GuestStream};

use crate::guest_output::GuestOutput;

/// Writes a boot's notes to stdout and its warnings to stderr.
struct ConsoleSink {
    guest: Rc<GuestOutput>,
}

impl BootSink for ConsoleSink {
    fn note(&self, line: &str) {
        println!("{line}");
    }

    fn warn(&self, line: &str) {
        eprintln!("{line}");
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
        eprintln!("{line}");
    }

    fn warn(&self, line: &str) {
        eprintln!("{line}");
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
        sink.warn(&line);
    }
}

/// The sink of `boot run` and `boot bench`. The guest's text goes to
/// `guest`.
pub(crate) fn console_sink(guest: Rc<GuestOutput>) -> Rc<dyn BootSink> {
    Rc::new(ConsoleSink { guest })
}

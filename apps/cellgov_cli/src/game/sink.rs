//! The CLI's rendering of a boot's narration.

use std::rc::Rc;

use cellgov_boot::{BootSink, GuestStream, Stream};
use cellgov_diag::{event, Record};
use cellgov_log::{message, recent_calls, RecentCalls};

use crate::boot_log::{copy, err_line, out_line};
use crate::guest_output::GuestOutput;

/// Writes a boot's stream of warnings to stderr, and its stream of notes to
/// stdout.
struct ConsoleSink {
    guest: Rc<GuestOutput>,
}

impl BootSink for ConsoleSink {
    fn record(&self, stream: Stream, record: &Record) {
        let print = match stream {
            Stream::Notes => out_line,
            Stream::Warnings => err_line,
            Stream::LogOnly => copy,
        };
        print(record.level, &message(&record.event));
    }

    fn recent_calls(&self) -> Option<&RecentCalls> {
        Some(recent_calls())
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
    fn record(&self, stream: Stream, record: &Record) {
        let print = match stream {
            Stream::Notes | Stream::Warnings => err_line,
            Stream::LogOnly => copy,
        };
        print(record.level, &message(&record.event));
    }

    fn recent_calls(&self) -> Option<&RecentCalls> {
        Some(recent_calls())
    }

    fn guest_text(&self, stream: GuestStream, bytes: &[u8]) {
        self.guest.write(stream, bytes);
    }
}

/// Reports the first LV2 host invariant break during the boot.
///
/// The bench witness reader skips this line because it has no `BENCH_` prefix.
pub(crate) fn report_first_invariant_break(rt: &cellgov_core::Runtime, sink: &dyn BootSink) {
    let seen = rt.lv2_host().observability();
    let Some((site, detail)) = seen
        .first_invariant_break
        .as_ref()
        .and_then(|first| first.split_once(": "))
    else {
        return;
    };
    // The detail can hold a string of the guest, such as a path or an argument
    // of a program, and it does not say where the string starts and ends.
    let detail = format!("{detail} (the first of {})", seen.invariant_break_count);
    sink.error(
        cellgov_boot::now(rt),
        event!(
            "lv2_invariant_break",
            "lv2 host invariant break at {site}: {detail}",
            site = site.to_string(),
            detail = cellgov_log::guest_bytes(detail.len() as u64, &detail),
        ),
    );
}

/// The sink of `boot run` and `boot bench`.
pub(crate) fn console_sink(guest: Rc<GuestOutput>) -> Rc<dyn BootSink> {
    Rc::new(ConsoleSink { guest })
}

#[cfg(test)]
#[path = "tests/sink_tests.rs"]
mod tests;

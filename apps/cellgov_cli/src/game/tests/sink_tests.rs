use super::*;

use cellgov_core::Runtime;
use cellgov_diag::{Level, Place};
use cellgov_log::MessagePart::{GuestBytes, Text};
use cellgov_log::{DEBUG_FILE, LATEST_FILE};
use cellgov_mem::GuestMemory;
use cellgov_testkit::scratch::scratch_labeled;
use cellgov_time::Budget;

use crate::boot_log::{close, hold, open, Subject};

/// Set on the copy of the test binary that prints with both sinks. The value
/// is the log folder of the copy.
const PRINTS: &str = "CELLGOV_SINK_TEST_PRINTS";

/// Starts each line of [`print_with`]. The test harness prints the name of the
/// test before the first one, on the same line.
const START: &str = "sink test: ";

/// Prints a record of each level on each stream with `sink`.
fn print_with(name: &'static str, sink: &dyn BootSink) {
    for level in [Level::Warn, Level::Info] {
        for stream in [Stream::LogOnly, Stream::Notes, Stream::Warnings] {
            let what = format!("{stream:?} {level:?}");
            // The mark of guest memory is for the log, so a stream shows only
            // its text.
            let event = event!(
                "test",
                "{start}{name} {what}",
                start = START,
                name,
                what = cellgov_log::guest_bytes(what.len() as u64, &what),
            );
            let at = Place::START;
            sink.record(stream, &Record { level, at, event });
        }
    }
}

/// The lines of [`print_with`] in `stream`, without their start.
fn printed(stream: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(stream);
    let lines = text.lines().filter_map(|line| line.split_once(START));
    lines.map(|(_, line)| line.to_string()).collect()
}

#[test]
fn a_sink_prints_a_record_on_its_stream_at_any_level() {
    if let Some(log) = std::env::var_os(PRINTS).map(std::path::PathBuf::from) {
        hold();
        let _tty = open(&log, &log, &Subject::default()).expect("open the log");
        print_with("console", &*console_sink(Rc::new(GuestOutput::muted())));
        let guest = GuestOutput::muted();
        print_with("stderr", &StderrSink { guest });
        close(0, false);
        return;
    }
    let scratch = scratch_labeled("sink");
    let log = scratch.join("log");
    let copy = std::process::Command::new(std::env::current_exe().expect("this binary"))
        .args(["--exact", "--nocapture", "--test-threads=1"])
        .arg("game::sink::tests::a_sink_prints_a_record_on_its_stream_at_any_level")
        .env(PRINTS, &log)
        .output()
        .expect("run the copy");
    assert!(copy.status.success(), "{copy:?}");
    assert_eq!(
        printed(&copy.stdout),
        ["console Notes Warn", "console Notes Info"]
    );
    assert_eq!(
        printed(&copy.stderr),
        [
            "console Warnings Warn",
            "console Warnings Info",
            "stderr Notes Warn",
            "stderr Warnings Warn",
            "stderr Notes Info",
            "stderr Warnings Info",
        ]
    );
    let run = std::fs::read_to_string(log.join(LATEST_FILE)).expect("read the pointer");
    let report = log.join(run.trim_end()).join(DEBUG_FILE);
    let report = std::fs::read(report).expect("read the log");
    let mut logged = printed(&report);
    logged.retain(|line| line.contains("LogOnly"));
    assert_eq!(
        logged,
        [
            "console <bytes 12: LogOnly Warn>",
            "console <bytes 12: LogOnly Info>",
            "stderr <bytes 12: LogOnly Warn>",
            "stderr <bytes 12: LogOnly Info>",
        ]
    );
}

#[test]
fn an_invariant_break_keeps_its_site_and_marks_its_detail() {
    let bytes = |count, shown| GuestBytes { count, shown };
    let mut rt = Runtime::new(GuestMemory::new(64), Budget::new(1), 1);
    rt.lv2_host_mut()
        .log_invariant_break("a.site", format_args!("path /a: b"));
    let errors = Errors::default();
    report_first_invariant_break(&rt, &errors);
    let said = errors.0.into_inner();
    let parts: Vec<_> = said
        .iter()
        .map(|line| cellgov_log::message_parts(line))
        .collect();
    assert_eq!(
        parts,
        [[
            Text("lv2 host invariant break at a.site: "),
            bytes(27, "path /a: b (the first of 1)"),
        ]]
    );
}

/// Keeps the text of each error of a boot.
#[derive(Default)]
struct Errors(std::cell::RefCell<Vec<String>>);

impl BootSink for Errors {
    fn record(&self, stream: Stream, record: &Record) {
        assert_eq!((stream, record.level), (Stream::Warnings, Level::Error));
        self.0.borrow_mut().push(message(&record.event));
    }

    fn guest_text(&self, _: GuestStream, _: &[u8]) {}
}

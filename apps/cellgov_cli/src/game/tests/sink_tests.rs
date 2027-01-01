use super::*;

use cellgov_core::{CallNumber, Runtime};
use cellgov_diag::{event, Level, Place};
use cellgov_log::{LATEST_FILE, LOG_FILE};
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

/// The step count of the run in the copy. Each record of [`print_with`] has an
/// earlier step, as the record of a hypercall that the runtime answers late.
const STEP: u64 = 7;

/// Prints with `sink` a record at Warn, Info and Debug on each stream.
fn print_with(name: &'static str, sink: &dyn BootSink) {
    for level in [Level::Warn, Level::Info, Level::Debug] {
        for stream in [
            Stream::LogOnly,
            Stream::Notes,
            Stream::Warnings,
            Stream::TerminalOnly,
        ] {
            let what = format!("{stream:?} {level:?}");
            // The mark of a dump is for the log, so a stream shows only its
            // text.
            let event = event!(
                "test",
                "{start}{name} {what}",
                start = START,
                name,
                what = cellgov_log::memory_dump(what.len() as u64, &what),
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
        let _guest = open(&log, &Subject::default(), Level::Info).expect("open the log");
        recent_calls().at_step(STEP);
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
        [
            "console Notes Warn",
            "console Notes Info",
            "console Notes Debug"
        ]
    );
    assert_eq!(
        printed(&copy.stderr),
        [
            "console Warnings Warn",
            "console TerminalOnly Warn",
            "console Warnings Info",
            "console TerminalOnly Info",
            "console Warnings Debug",
            "console TerminalOnly Debug",
            "stderr Notes Warn",
            "stderr Warnings Warn",
            "stderr TerminalOnly Warn",
            "stderr Notes Info",
            "stderr Warnings Info",
            "stderr TerminalOnly Info",
            "stderr Notes Debug",
            "stderr Warnings Debug",
            "stderr TerminalOnly Debug",
        ]
    );
    let run = std::fs::read_to_string(log.join(LATEST_FILE)).expect("read the pointer");
    let run = log.join(run.trim_end());
    // The log has each stream but TerminalOnly, down to Info. The dump file has
    // the dumps of all three levels.
    let streams = |levels: &'static [&'static str], text: fn(&str) -> String| -> Vec<String> {
        let sinks = ["console", "stderr"].into_iter();
        let lines = sinks.flat_map(move |sink| {
            let levels = levels.iter();
            levels.flat_map(move |level| {
                let streams = ["LogOnly", "Notes", "Warnings"].into_iter();
                streams.map(move |stream| format!("{sink} {}", text(&format!("{stream} {level}"))))
            })
        });
        lines.collect()
    };
    let own = std::fs::read(run.join(LOG_FILE)).expect("read the log");
    let in_file = |what: &str| format!("<{} bytes in memory.log>", what.len());
    assert_eq!(printed(&own), streams(&["Warn", "Info"], in_file));
    let own = String::from_utf8_lossy(&own);
    let step = format!("{STEP:>12} ");
    for line in own.lines().filter(|line| line.contains(START)) {
        assert!(line.starts_with(&step), "{line}");
    }
    let memory = std::fs::read(run.join("memory.log")).expect("read the dumps");
    let every = &["Warn", "Info", "Debug"];
    assert_eq!(printed(&memory), streams(every, str::to_owned));
}

#[test]
fn an_invariant_break_names_its_site_and_its_detail() {
    // A call with no name shows its kind.
    let rows = [
        (None, "path /a: b"),
        (
            Some(CallNumber::System(22)),
            "sys_process_exit (22) path /a: b",
        ),
        (
            Some(CallNumber::System(1024)),
            "system call 1024 path /a: b",
        ),
    ];
    for (call, detail) in rows {
        let mut rt = Runtime::new(GuestMemory::new(64), Budget::new(1), 1);
        let host = rt.lv2_host_mut();
        match call {
            Some(call) => host.log_call_break("a.site", call, format_args!("path /a: b")),
            None => host.log_invariant_break("a.site", format_args!("path /a: b")),
        }
        let errors = Errors::default();
        report_first_invariant_break(&rt, &errors);
        assert_eq!(
            errors.0.into_inner(),
            [format!(
                "lv2 host invariant break at a.site: {detail} (the first of 1)"
            )]
        );
    }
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

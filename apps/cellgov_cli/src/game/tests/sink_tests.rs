use super::*;

use cellgov_boot::MessagePart::{GuestBytes, Text};
use cellgov_core::Runtime;
use cellgov_mem::GuestMemory;
use cellgov_time::Budget;

/// Set on the copy of the test binary that prints with both sinks.
const PRINTS: &str = "CELLGOV_SINK_TEST_PRINTS";

/// Starts each line of [`print_with`]. The test harness prints the name of the
/// test before the first one, on the same line.
const START: &str = "sink test: ";

const LEVELS: [LineLevel; 3] = [LineLevel::Warn, LineLevel::Info, LineLevel::Debug];

/// Prints one line with each method of `sink`.
fn print_with(name: &str, sink: &dyn BootSink) {
    // The mark of guest memory is for the log, so a stream shows only its text.
    let line = |method: &str| {
        let marked = cellgov_boot::guest_bytes(method.len() as u64, method);
        format!("{START}{name} {marked}")
    };
    sink.note(&line("note"));
    sink.warn(&line("warn"));
    sink.debug(&line("debug"));
    sink.trace(&line("trace"));
    for level in LEVELS {
        sink.note_at(level, &line(&format!("note_at {level:?}")));
        sink.warn_at(level, &line(&format!("warn_at {level:?}")));
    }
}

/// The lines of [`print_with`] in `stream`, without their start.
fn printed(stream: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(stream);
    let lines = text.lines().filter_map(|line| line.split_once(START));
    lines.map(|(_, line)| line.to_string()).collect()
}

#[test]
fn each_method_of_a_sink_prints_on_its_stream() {
    if std::env::var_os(PRINTS).is_some() {
        print_with("console", &*console_sink(Rc::new(GuestOutput::muted())));
        let guest = GuestOutput::muted();
        print_with("stderr", &StderrSink { guest });
        return;
    }
    let copy = std::process::Command::new(std::env::current_exe().expect("this binary"))
        .args(["--exact", "--nocapture", "--test-threads=1"])
        .arg("game::sink::tests::each_method_of_a_sink_prints_on_its_stream")
        .env(PRINTS, "1")
        .output()
        .expect("run the copy");
    assert!(copy.status.success(), "{copy:?}");
    let notes = [
        "note",
        "debug",
        "trace",
        "note_at Warn",
        "note_at Info",
        "note_at Debug",
    ];
    let warnings = ["warn", "warn_at Warn", "warn_at Info", "warn_at Debug"];
    let all = [
        "note",
        "warn",
        "debug",
        "trace",
        "note_at Warn",
        "warn_at Warn",
        "note_at Info",
        "warn_at Info",
        "note_at Debug",
        "warn_at Debug",
    ];
    let console = |methods: &[&str]| -> Vec<String> {
        let lines = methods.iter().map(|method| format!("console {method}"));
        lines.collect()
    };
    let mut on_stderr = console(&warnings);
    on_stderr.extend(all.iter().map(|method| format!("stderr {method}")));
    assert_eq!(printed(&copy.stdout), console(&notes));
    assert_eq!(printed(&copy.stderr), on_stderr);
}

#[test]
fn an_invariant_break_keeps_its_site_and_marks_its_detail() {
    let bytes = |count, shown| GuestBytes { count, shown };
    let rows = [
        (
            "a site and its detail",
            "lv2 host invariant break at a.site: path /a: b (the first of 1)",
            vec![
                Text("lv2 host invariant break at a.site: "),
                bytes(27, "path /a: b (the first of 1)"),
            ],
        ),
        ("no site", "no site", vec![bytes(7, "no site")]),
    ];
    for (row, line, parts) in rows {
        let marked = with_detail_marked(line);
        assert_eq!(cellgov_boot::message_parts(&marked), parts, "{row}");
    }
    // The warning of a boot takes the same marks.
    let mut rt = Runtime::new(GuestMemory::new(64), Budget::new(1), 1);
    rt.lv2_host_mut()
        .log_invariant_break("a.site", format_args!("path /a: b"));
    let warnings = Warnings::default();
    warn_first_invariant_break(&rt, &warnings);
    let said = warnings.0.into_inner();
    let parts: Vec<_> = said
        .iter()
        .map(|line| cellgov_boot::message_parts(line))
        .collect();
    assert_eq!(
        parts,
        [[
            Text("lv2 host invariant break at a.site: "),
            bytes(27, "path /a: b (the first of 1)"),
        ]]
    );
}

/// Keeps each warning of a boot.
#[derive(Default)]
struct Warnings(std::cell::RefCell<Vec<String>>);

impl BootSink for Warnings {
    fn note(&self, _: &str) {}

    fn warn(&self, line: &str) {
        self.0.borrow_mut().push(line.to_string());
    }

    fn guest_text(&self, _: GuestStream, _: &[u8]) {}
}

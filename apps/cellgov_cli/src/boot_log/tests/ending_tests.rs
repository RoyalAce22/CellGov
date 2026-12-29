use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::Instant;

use cellgov_testkit::scratch::scratch_labeled;

use super::super::folder::REPORT_FILE;
use super::super::head::Subject;
use super::super::lines::{copy, hold, inside_a_write, open};
use super::super::record::Level;
use super::*;

#[test]
fn the_last_record_says_the_exit_the_outcome_the_steps_and_the_time() {
    let stop = Some(Stop {
        outcome: "guest fault",
        steps: 6,
    });
    let exit = |code, failed| End::Exit { code, failed };
    let rows = [
        (
            exit(10, false),
            stop,
            "run: ended, exit 10, guest fault, 6 steps, 12.0 s",
        ),
        // A command can fail after its boot stopped.
        (exit(14, true), stop, "run: ended, exit 14, error, 12.0 s"),
        (exit(1, true), None, "run: ended, exit 1, error, 12.0 s"),
        (exit(0, false), None, "run: ended, exit 0, 12.0 s"),
        (End::Panic, None, "run: ended, exit 101, panic, 12.0 s"),
        (End::Interrupt, None, "run: ended, Ctrl-C, 12.0 s"),
    ];
    for (end, stop, expected) in rows {
        assert_eq!(end.text(stop, Duration::from_millis(12_004)), expected);
    }
}

/// Set on the copy of the test binary that the test starts: the way in which
/// that copy ends.
const WAY: &str = "CELLGOV_BOOT_LOG_END";
/// The log folder of that copy.
const DIR: &str = "CELLGOV_BOOT_LOG_END_DIR";

/// More than any end of the copy takes, and less than the time after which
/// the gate stops a test.
const LIMIT: Duration = Duration::from_secs(8);
/// The time between two looks at the copy.
const POLL: Duration = Duration::from_millis(5);
/// More than a command takes from the end of its log to its exit.
const COMMAND_END: Duration = Duration::from_millis(200);

/// Opens a log in `dir` and ends in the named way.
fn end_by(way: &str, dir: &Path) {
    hold();
    open(dir, dir, &Subject::default()).expect("open the log");
    copy(Level::Info, "test: before");
    let boot = |work: fn()| {
        let named = std::thread::Builder::new().name("boot".to_string());
        named.spawn(work).expect("start a thread").join()
    };
    match way {
        "a panic" => drop(boot(|| {
            let _log = CloseOnPanic;
            let dir = std::env::var_os(DIR).expect("a log folder");
            panic!("no file {}", Path::new(&dir).join("x").display());
        })),
        "a panic inside a write to the log" => drop(boot(|| {
            let _log = CloseOnPanic;
            inside_a_write(|| panic!("inside"));
        })),
        "a panic of a thread that the command goes on without" => {
            drop(boot(|| panic!("beside")));
            copy(Level::Info, "test: after");
            close(0, false);
        }
        "Ctrl-C" => cellgov_terminal::interrupt::exit_interrupted(),
        "Ctrl-C while a write to the log hangs" => {
            let (locked, is_locked) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                inside_a_write(|| {
                    locked.send(()).expect("the test waits");
                    std::thread::sleep(2 * LIMIT);
                });
            });
            is_locked.recv().expect("the lock is held");
            cellgov_terminal::interrupt::exit_interrupted();
        }
        "Ctrl-C while a write to stderr hangs" => {
            let (locked, is_locked) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _held = crate::guest_output::host_stderr().lock();
                locked.send(()).expect("the test waits");
                std::thread::sleep(2 * LIMIT);
            });
            is_locked.recv().expect("the lock is held");
            cellgov_terminal::interrupt::exit_interrupted();
        }
        "Ctrl-C while the command ends" => {
            finish(End::Interrupt);
            std::thread::spawn(|| {
                close(0, false);
                std::process::exit(0);
            });
            std::thread::sleep(COMMAND_END);
            cellgov_terminal::interrupt::exit_interrupted();
        }
        _ => panic!("no way {way:?}"),
    }
}

/// Runs this binary's copy that ends in the `way`, and returns its status.
fn run_copy(way: &str, dir: &Path) -> ExitStatus {
    let mut child = Command::new(std::env::current_exe().expect("this binary"))
        .arg("each_abnormal_end_leaves_its_records_in_a_bounded_time")
        .env(WAY, way)
        .env(DIR, dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the copy");
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("ask for the status") {
            return status;
        }
        if start.elapsed() > LIMIT {
            child.kill().expect("stop the copy");
            child.wait().expect("reap the copy");
            panic!("{way}: the copy did not end");
        }
        std::thread::sleep(POLL);
    }
}

/// The records of `report` after its head, without their times.
fn records(report: &str) -> Vec<String> {
    let mut records = Vec::new();
    for line in report.lines().skip(8) {
        let text = &line["    0.000000 ".len()..];
        let untimed = match text.strip_prefix("INFO  run: ended, ") {
            Some(end) => {
                let (how, time) = end.rsplit_once(", ").expect("a time");
                assert!(time.ends_with(" s"), "{line}");
                format!("INFO  run: ended, {how}")
            }
            None => text.to_string(),
        };
        records.push(untimed);
    }
    records
}

#[test]
fn each_abnormal_end_leaves_its_records_in_a_bounded_time() {
    if let (Some(way), Some(dir)) = (std::env::var_os(WAY), std::env::var_os(DIR)) {
        end_by(way.to_str().expect("a way"), Path::new(&dir));
        return;
    }
    let before = "INFO  test: before";
    let panicked = "INFO  run: ended, exit 101, panic";
    let interrupted = "INFO  run: ended, Ctrl-C";
    let rows: [(&str, bool, &[&str]); 7] = [
        ("Ctrl-C", true, &[before, interrupted]),
        (
            "Ctrl-C while a write to stderr hangs",
            true,
            &[before, interrupted],
        ),
        ("Ctrl-C while a write to the log hangs", true, &[before]),
        (
            "Ctrl-C while the command ends",
            true,
            &[before, interrupted],
        ),
        (
            "a panic",
            false,
            &[
                before,
                "ERROR panic: thread 'boot': no file <vfs>/x",
                "|   at ",
                panicked,
            ],
        ),
        (
            "a panic inside a write to the log",
            false,
            &[
                before,
                "ERROR panic: thread 'boot': inside",
                "|   at ",
                panicked,
            ],
        ),
        (
            "a panic of a thread that the command goes on without",
            false,
            &[
                before,
                "ERROR panic: thread 'boot': beside",
                "|   at ",
                "INFO  test: after",
                "INFO  run: ended, exit 0",
            ],
        ),
    ];
    let scratch = scratch_labeled("boot_log_ends");
    for (at, (way, by_interrupt, expected)) in rows.into_iter().enumerate() {
        let dir = scratch.join(at.to_string());
        let status = run_copy(way, &dir);
        assert_eq!(
            cellgov_terminal::interrupt::was_interrupted(status),
            by_interrupt,
            "{way}: {status}"
        );
        let run = std::fs::read_dir(&dir)
            .expect("read the log folder")
            .map(|entry| entry.expect("an entry").path())
            .next()
            .expect("the run of the copy");
        let report = std::fs::read_to_string(run.join(REPORT_FILE)).expect("read the report");
        let mut found = records(&report);
        for record in &mut found {
            if let Some(place) = record.strip_prefix("|   at ") {
                assert!(place.contains("ending_tests.rs:"), "{way}: {report}");
                *record = "|   at ".to_string();
            }
        }
        assert_eq!(found, expected, "{way}: {report}");
    }
}

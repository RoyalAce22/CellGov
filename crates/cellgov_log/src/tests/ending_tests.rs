use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Instant;

use cellgov_diag::{CallNumber, Thread};
use cellgov_ps3_abi::lv2::syscall::{PROCESS_GETPID, TIMER_USLEEP};
use cellgov_terminal::ending::{record_ends, EndRecorder};
use cellgov_testkit::scratch::scratch_labeled;

use super::*;
use crate::capped::Limits;
use crate::folder::{DEBUG_FILE, LATEST_FILE, REPORT_FILE, TTY_FILE};
use crate::head::Subject;
use crate::lines::{copy, hold, inside_a_write, limit, open, show, Program, TtyLog};
use crate::recent::{recent_calls, CallEnd, RecentCall};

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

/// Opens a log in `dir` that gets the ends of this process.
fn open_in(dir: &Path) -> TtyLog {
    let (subject, program) = (Subject::default(), Program::default());
    let watch = || {
        record_ends(EndRecorder {
            panicked,
            interrupted,
        });
    };
    open(dir, dir, &subject, &program, watch).expect("open the log")
}

/// The lines of the history of [`note_calls`].
const HISTORY: [&str; 6] = [
    "| recent calls:",
    "|   lv2: sys_process_getpid (1) returned 0x1000300: args 0x0 0x0 0x0 0x0 0x0 0x0 0x0 0x0, \
     pc 0x10004, thread 0, step 2",
    "| no return seen:",
    "|   lv2: sys_timer_usleep (141): args 0x32 0x0 0x0 0x0 0x0 0x0 0x0 0x0, pc 0x10004, \
     thread 1, step 1",
    "| recent pcs:",
    "|   thread 0: 0x10008",
];

/// Notes a call that blocks, a call that returns, and a PC.
fn note_calls() {
    let call = |number, thread, step, first| RecentCall {
        number: CallNumber::System(number),
        thread: Thread::Hardware(thread),
        step,
        pc: Some(0x1_0004),
        args: [first, 0, 0, 0, 0, 0, 0, 0],
    };
    let calls = recent_calls();
    calls.made(call(TIMER_USLEEP, 1, 1, 50), None);
    let returned = CallEnd::Returned(0x100_0300);
    calls.made(call(PROCESS_GETPID, 0, 2, 0), Some(returned));
    calls.at_pc(Thread::Hardware(0), 0x1_0008, 3);
}

/// Opens a log in `dir` and ends in the named way.
fn end_by(way: &str, dir: &Path) {
    hold(show);
    open_in(dir);
    copy(Level::Info, "test: before");
    note_calls();
    let boot = |work: fn()| {
        let named = std::thread::Builder::new().name("boot".to_string());
        named.spawn(work).expect("start a thread").join()
    };
    match way {
        "a panic" => drop(boot(|| {
            let _log = CloseOnPanic::new();
            let dir = std::env::var_os(DIR).expect("a log folder");
            panic!("no file {}", Path::new(&dir).join("x").display());
        })),
        "a panic inside a write to the log" => drop(boot(|| {
            let _log = CloseOnPanic::new();
            inside_a_write(|| panic!("inside"));
        })),
        "a panic of a thread that the command goes on without" => {
            drop(boot(|| panic!("beside")));
            copy(Level::Info, "test: after");
            close(0, false);
        }
        "a panic inside a write to the log that the command goes on without" => {
            drop(boot(|| inside_a_write(|| panic!("beside"))));
            copy(Level::Info, "test: after");
            close(0, false);
        }
        "a panic inside a change of the history" => drop(boot(|| {
            let _log = CloseOnPanic::new();
            recent_calls().inside_a_change(|| panic!("inside"));
        })),
        "Ctrl-C while a change of the history hangs" => {
            let (locked, is_locked) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                recent_calls().inside_a_change(|| {
                    locked.send(()).expect("the test waits");
                    std::thread::sleep(2 * LIMIT);
                });
            });
            is_locked.recv().expect("the lock is held");
            cellgov_terminal::interrupt::exit_interrupted();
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
                let _held = std::io::stderr().lock();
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

/// Runs a copy of this binary that ends in the `way` inside `test`, and
/// returns its status.
fn run_copy(test: &str, way: &str, dir: &Path) -> ExitStatus {
    let mut child = Command::new(std::env::current_exe().expect("this binary"))
        .arg(test)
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

/// The one run folder in `dir`.
fn run_of(dir: &Path) -> PathBuf {
    let name = std::fs::read_to_string(dir.join(LATEST_FILE)).expect("read the pointer");
    dir.join(name.trim_end())
}

/// The text of each file in `run`, by its name.
fn files(run: &Path) -> BTreeMap<String, String> {
    let entries = std::fs::read_dir(run).expect("read the run folder");
    let files = entries.map(|entry| {
        let entry = entry.expect("an entry");
        let name = entry.file_name().into_string().expect("a name");
        let text = std::fs::read_to_string(entry.path()).expect("read a file");
        (name, text)
    });
    files.collect()
}

/// The limits of the boot that [`print_and_die`] runs.
const SMALL: Limits = Limits {
    start: 1500,
    end: 600,
};

/// The exit code of that boot. No panic gives it.
const DIED: i32 = 3;

/// The 34 bytes that the guest of that boot prints with the message `index`.
fn guest_text(index: u32) -> String {
    format!("the text of the guest, number {index:03}\n")
}

/// Logs 100 messages and 100 texts of the guest, and dies with no end.
fn print_and_die(dir: &Path) {
    hold(show);
    let mut tty = open_in(dir);
    limit(&mut tty, SMALL);
    for index in 0..100 {
        tty.write(guest_text(index).as_bytes());
        copy(Level::Info, &format!("test: message {index}"));
    }
    // This ends the process without the end of the log, as a kill does. An
    // abort can wait for the crash report of the host.
    std::process::exit(DIED);
}

#[test]
fn a_boot_that_dies_past_the_limits_leaves_the_start_and_the_end_of_both_logs() {
    if let Some(dir) = std::env::var_os(DIR) {
        print_and_die(Path::new(&dir));
    }
    let scratch = scratch_labeled("boot_log_dies");
    let dir = scratch.join("log");
    let test = "a_boot_that_dies_past_the_limits_leaves_the_start_and_the_end_of_both_logs";
    let status = run_copy(test, "with no end", &dir);
    assert_eq!(status.code(), Some(DIED));
    let files = files(&run_of(&dir));
    let ends = |log: &str| -> Vec<(u64, &str)> {
        let prefix = format!("{log}.end-");
        let ends = files.iter().filter_map(|(name, text)| {
            let offset = name.strip_prefix(&prefix)?.strip_suffix(".log")?;
            Some((offset.parse().expect("an offset"), text.as_str()))
        });
        ends.collect()
    };

    // The end file at 2100 is gone.
    let printed: String = (0..100).map(guest_text).collect();
    assert_eq!(files[TTY_FILE], printed[..1500]);
    assert_eq!(
        ends("TTY"),
        [(2700, &printed[2700..3300]), (3300, &printed[3300..])]
    );

    let report = &files[DEBUG_FILE];
    let cut = "WARN  boot log: cut: debug.log, limit 1500 bytes\n";
    assert!(report.starts_with("CellGov log, format 5\n"), "{report}");
    assert!(report.ends_with(cut), "{report}");
    let [(oldest, first), (newest, last)] = ends("debug")[..] else {
        panic!("two end files: {:?}", files.keys());
    };
    assert_eq!(newest, oldest + first.len() as u64);
    assert!(last.ends_with(" INFO  test: message 99\n"), "{last}");
    let missing = oldest - report.len() as u64;
    let gap = format!(
        "WARN  boot log: cut: {missing} bytes missing between debug.log and \
         debug.end-{oldest:012}.log"
    );
    let notice = last.lines().next().expect("a record");
    assert_eq!(notice.get("    0.000000 ".len()..), Some(gap.as_str()));
}

#[test]
fn each_abnormal_end_leaves_its_records_in_a_bounded_time() {
    if let (Some(way), Some(dir)) = (std::env::var_os(WAY), std::env::var_os(DIR)) {
        end_by(way.to_str().expect("a way"), Path::new(&dir));
        return;
    }
    let before = "INFO  test: before";
    let panicked = "INFO  run: ended, exit 101, panic";
    let interrupted = &[
        before,
        "INFO  run: stopped by Ctrl-C",
        "<history>",
        "INFO  run: ended, Ctrl-C",
    ][..];
    let in_use = "| recent calls: in use";
    let goes_on = &[
        before,
        "ERROR panic: thread 'boot': beside",
        "|   at ",
        "<history>",
        "INFO  test: after",
        "INFO  run: ended, exit 0",
    ][..];
    let rows: [(&str, bool, &[&str]); 10] = [
        ("Ctrl-C", true, interrupted),
        ("Ctrl-C while a write to stderr hangs", true, interrupted),
        ("Ctrl-C while a write to the log hangs", true, &[before]),
        (
            "Ctrl-C while a change of the history hangs",
            true,
            &[before, interrupted[1], in_use, interrupted[3]],
        ),
        ("Ctrl-C while the command ends", true, interrupted),
        (
            "a panic",
            false,
            &[
                before,
                "FATAL panic: thread 'boot': no file <vfs>/x",
                "|   at ",
                "<history>",
                panicked,
            ],
        ),
        (
            "a panic inside a write to the log",
            false,
            &[
                before,
                "FATAL panic: thread 'boot': inside",
                "|   at ",
                "<history>",
                panicked,
            ],
        ),
        (
            "a panic inside a change of the history",
            false,
            &[
                before,
                "FATAL panic: thread 'boot': inside",
                "|   at ",
                in_use,
                panicked,
            ],
        ),
        (
            "a panic of a thread that the command goes on without",
            false,
            goes_on,
        ),
        (
            "a panic inside a write to the log that the command goes on without",
            false,
            goes_on,
        ),
    ];
    let scratch = scratch_labeled("boot_log_ends");
    for (at, (way, by_interrupt, expected)) in rows.into_iter().enumerate() {
        let dir = scratch.join(at.to_string());
        let test = "each_abnormal_end_leaves_its_records_in_a_bounded_time";
        let status = run_copy(test, way, &dir);
        assert_eq!(
            cellgov_terminal::interrupt::was_interrupted(status),
            by_interrupt,
            "{way}: {status}"
        );
        let mut files = files(&run_of(&dir));
        let report = files.remove(DEBUG_FILE).expect("the report");
        let brief = files.remove(REPORT_FILE).expect("the brief log");
        let histories = |log: &str| records(log).join("\n").matches(&HISTORY.join("\n")).count();
        assert_eq!(histories(&brief), histories(&report), "{way}: {brief}");
        let lines = records(&report).join("\n");
        let lines = lines.replace(&HISTORY.join("\n"), "<history>");
        let mut found: Vec<String> = lines.split('\n').map(str::to_owned).collect();
        for record in &mut found {
            if let Some(place) = record.strip_prefix("|   at ") {
                assert!(place.contains("ending_tests.rs:"), "{way}: {report}");
                *record = "|   at ".to_string();
            }
        }
        assert_eq!(found, expected, "{way}: {report}");
    }
}

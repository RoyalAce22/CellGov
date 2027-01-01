use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use cellgov_diag::{CallNumber, Thread};
use cellgov_ps3_abi::lv2::syscall::{PROCESS_GETPID, TIMER_USLEEP};
use cellgov_terminal::ending::{record_ends, EndRecorder};
use cellgov_testkit::scratch::scratch_labeled;

use super::*;
use crate::capped::Limits;
use crate::folder::{GAME_FILE, KERNEL_FILE, LATEST_FILE, LOG_FILE, TIMELINE_FILE};
use crate::guest_text::TextSource;
use crate::head::Subject;
use crate::lines::{copy, hold, inside_a_write, limit, open, show, GuestLog, Program};
use crate::recent::{recent_calls, CallEnd, RecentCall};

#[test]
fn the_last_record_says_the_exit_the_outcome_and_the_steps() {
    let stop = Some(Stop {
        outcome: "guest fault",
        steps: 6,
    });
    let exit = |code, failed| End::Exit { code, failed };
    let rows = [
        (
            exit(10, false),
            stop,
            "run: ended, exit 10, guest fault, 6 steps",
        ),
        // A command can fail after its boot stopped.
        (exit(14, true), stop, "run: ended, exit 14, error"),
        (exit(1, true), None, "run: ended, exit 1, error"),
        (exit(0, false), None, "run: ended, exit 0"),
        (End::Panic, None, "run: ended, exit 101, panic"),
        (End::Interrupt, None, "run: ended, Ctrl-C"),
    ];
    for (end, stop, expected) in rows {
        assert_eq!(end.text(stop), expected);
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
fn open_in(dir: &Path) -> GuestLog {
    hold(show);
    let (subject, program) = (Subject::default(), Program::default());
    let watch = || {
        record_ends(EndRecorder {
            panicked,
            interrupted,
        });
    };
    open(dir, &subject, &program, Level::Info, watch).expect("open the log")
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

/// Starts a boot in this thread, with a log in `dir`. The guest leaves a line
/// with no end.
fn start_boot(dir: &Path) {
    let mut log = open_in(dir);
    copy(Level::Info, "test: before");
    note_calls();
    log.write(TextSource::Kernel, b"cut off");
}

/// Opens a log in `dir` and ends in the named way.
fn end_by(way: &str, dir: &Path) {
    let dir = dir.to_path_buf();
    let run = |name: &str, work: Box<dyn FnOnce() + Send>| {
        let named = std::thread::Builder::new().name(name.to_string());
        named.spawn(work).expect("start a thread").join()
    };
    // The boot runs on the thread that panics.
    let boot = |dir: PathBuf, work: fn(&Path)| {
        let work = move || {
            start_boot(&dir);
            let _log = CloseOnPanic::new();
            work(&dir);
        };
        drop(run("boot", Box::new(work)));
    };
    match way {
        "a panic" => {
            return boot(dir, |dir| {
                panic!("no file {}", dir.join("x").display());
            });
        }
        "a panic inside a write to the log" => {
            return boot(dir, |_| inside_a_write(|| panic!("inside")));
        }
        "a panic inside a change of the history" => {
            return boot(dir, |_| {
                recent_calls().inside_a_change(|| panic!("inside"));
            });
        }
        _ => {}
    }
    start_boot(&dir);
    match way {
        "a close" => close(1, true),
        "a panic of a thread that the command goes on without" => {
            drop(run("beside", Box::new(|| panic!("beside"))));
            copy(Level::Info, "test: after");
            close(0, false);
        }
        "a panic inside a write to the log that the command goes on without" => {
            let work = || inside_a_write(|| panic!("beside"));
            drop(run("beside", Box::new(work)));
            copy(Level::Info, "test: after");
            close(0, false);
        }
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

/// The lines of `log` after its head, without the spaces before the step. The
/// history of [`note_calls`] is `<history>`, and a line with a place in this file
/// is `| at`.
fn records(log: &str) -> Vec<String> {
    let lines: Vec<&str> = log.lines().skip(9).map(str::trim_start).collect();
    let lines = lines.join("\n").replace(&HISTORY.join("\n"), "<history>");
    let lines = lines.lines().map(|line| {
        let is_place = line.starts_with("|   at ") && line.contains("ending_tests.rs:");
        if is_place { "| at" } else { line }.to_owned()
    });
    lines.collect()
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
    let mut log = open_in(dir);
    limit(SMALL);
    let game = TextSource::Game {
        process: None,
        channel: 0,
    };
    for index in 0..100 {
        log.write(game, guest_text(index).as_bytes());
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
            let (offset, _) = name.strip_prefix(&prefix)?.split_once('.')?;
            Some((offset.parse().expect("an offset"), text.as_str()))
        });
        ends.collect()
    };

    // The end file at 2100 is gone.
    let printed: String = (0..100).map(guest_text).collect();
    assert_eq!(files[GAME_FILE], printed[..1500]);
    assert_eq!(
        ends("game"),
        [(2700, &printed[2700..3300]), (3300, &printed[3300..])]
    );

    for name in [LOG_FILE, TIMELINE_FILE] {
        let log = &files[name];
        let cut = format!("WARN  boot log: cut: {name}, limit 1500 bytes\n");
        assert!(log.starts_with("CellGov log, format 6\n"), "{log}");
        assert!(log.ends_with(&cut), "{log}");
        let [(oldest, first), (newest, last)] = ends(name.trim_end_matches(".log"))[..] else {
            panic!("two end files: {:?}", files.keys());
        };
        assert_eq!(newest, oldest + first.len() as u64);
        assert!(last.ends_with(" INFO  test: message 99\n"), "{last}");
        let dropped = oldest - log.len() as u64;
        let gap = format!(
            "WARN  boot log: cut: {dropped} bytes dropped at {} of {name}",
            log.len()
        );
        let notice = last.lines().next().expect("a record");
        assert_eq!(notice.trim_start(), format!("0 {gap}"));
    }
}

#[test]
fn each_abnormal_end_leaves_its_records_in_a_bounded_time() {
    if let (Some(way), Some(dir)) = (std::env::var_os(WAY), std::env::var_os(DIR)) {
        end_by(way.to_str().expect("a way"), Path::new(&dir));
        return;
    }
    let before = "0 INFO  test: before";
    // The part of a line that the guest did not end.
    let text = "3 TEXT  kernel: cut off";
    let panicked = "3 INFO  run: ended, exit 101, panic";
    let interrupted = &[
        before,
        text,
        "3 INFO  run: stopped by Ctrl-C",
        "<history>",
        "3 INFO  run: ended, Ctrl-C",
    ][..];
    let in_use = "| recent calls: in use";
    // The record of the other thread has no step, so it is last.
    let goes_on = &[
        before,
        "3 INFO  test: after",
        text,
        "3 INFO  run: ended, exit 0",
        "- ERROR panic: thread 'beside': beside",
        "| at",
        "<history>",
    ][..];
    let no_file = format!(
        "3 FATAL panic: thread 'boot': no file ..{}x",
        std::path::MAIN_SEPARATOR
    );
    let rows: [(&str, bool, &[&str]); 11] = [
        (
            "a close",
            false,
            &[before, text, "3 INFO  run: ended, exit 1, error"],
        ),
        ("Ctrl-C", true, interrupted),
        ("Ctrl-C while a write to stderr hangs", true, interrupted),
        ("Ctrl-C while a write to the log hangs", true, &[before]),
        (
            "Ctrl-C while a change of the history hangs",
            true,
            &[before, text, interrupted[2], in_use, interrupted[4]],
        ),
        ("Ctrl-C while the command ends", true, interrupted),
        (
            "a panic",
            false,
            &[before, &no_file, "| at", "<history>", text, panicked],
        ),
        (
            "a panic inside a write to the log",
            false,
            &[
                before,
                text,
                "3 FATAL panic: thread 'boot': inside",
                "| at",
                "<history>",
                panicked,
            ],
        ),
        (
            "a panic inside a change of the history",
            false,
            &[
                before,
                "3 FATAL panic: thread 'boot': inside",
                "| at",
                in_use,
                text,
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
        let files = files(&run_of(&dir));
        assert_eq!(files[KERNEL_FILE], "cut off", "{way}");
        let own: Vec<&str> = expected.iter().copied().filter(|l| *l != text).collect();
        assert_eq!(records(&files[LOG_FILE]), own, "{way}");
        // The messages of another thread are only in the other log.
        let timeline = expected.iter().copied();
        let timeline: Vec<&str> = timeline.take_while(|l| !l.starts_with('-')).collect();
        assert_eq!(records(&files[TIMELINE_FILE]), timeline, "{way}");
        // A run with an end record also has its duration in the head.
        let ended = expected.iter().any(|line| line.contains("run: ended"));
        for name in [LOG_FILE, TIMELINE_FILE] {
            let duration = files[name].lines().nth(3).expect("the duration");
            assert_eq!(
                duration.trim_end().ends_with(" s"),
                ended,
                "{way}: {duration}"
            );
        }
    }
}

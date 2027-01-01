use std::path::PathBuf;

use cellgov_testkit::scratch::scratch_labeled;

use super::*;
use crate::capped::Limits;
use crate::ending::close;
use crate::folder::{DEBUG_FILE, REPORT_FILE};

/// The least time between the hold and the open of a log.
const HOLD: Duration = Duration::from_millis(50);

/// More than the compression of a small log takes, and less than the time after
/// which the gate stops a test.
const LIMIT: Duration = Duration::from_secs(8);
/// The time between two looks at a folder.
const POLL: Duration = Duration::from_millis(5);

/// The entries of `dir`, sorted.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read the folder")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    entries.sort();
    entries
}

#[test]
fn a_log_holds_the_guests_bytes_and_each_line_from_the_hold_to_the_close() {
    // Only this test opens the log of the process. Other tests of the process
    // can print while it is open, so each line of this one has a mark.
    const COLUMNS: usize = "    0.000000 INFO  ".len();
    let own = |report: &str| -> Vec<String> {
        let texts = report.split_inclusive('\n').filter_map(|line| {
            let text = line.get(COLUMNS..)?;
            let own = text.starts_with("log test: ")
                || text == "log test\n"
                || text.starts_with("guest: ")
                || text.starts_with("boot log: ");
            own.then(|| line["    0.000000 ".len()..].to_string())
        });
        texts.collect()
    };
    let times = |report: &str| -> Vec<f64> {
        let times = report.lines().skip(8).filter_map(|line| line.get(..12));
        times.filter_map(|time| time.trim().parse().ok()).collect()
    };
    let scratch = scratch_labeled("boot_log_lines");
    let dir = scratch.join("log");

    // A command with no log.
    copy(Level::Warn, "log test: before");
    let subject = Subject {
        id: Some(format!("in {}", dir.display())),
        title: None,
        firmware: Some(format!("4.93 {}", dir.display())),
        paths: Vec::new(),
    };
    let program = Program::default();
    let no_start = || panic!("no log is open");
    assert!(open(&dir, &scratch, &subject, &program, no_start).is_none());
    assert!(!dir.exists());

    // A folder that the host refuses: the boot goes on without a log.
    let file = scratch.join("file");
    std::fs::write(&file, "").expect("write a file");
    hold(show);
    assert!(open(&file, &scratch, &subject, &program, no_start).is_none());
    copy(Level::Info, "log test: no log takes this");
    close(0, false);

    // Two runs that ended, each with a large log.
    let old = [1, 2].map(|seconds| {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        let run = RunFolder::create(&dir, start, "t-fw1.00", 1).expect("create a run");
        std::fs::write(run.path.join(TTY_FILE), vec![0; 1 << 20]).expect("write a log");
        run.path.clone()
    });

    hold(show);
    copy(Level::Warn, &format!("log test: held {}", dir.display()));
    std::thread::sleep(HOLD);
    let mut started = false;
    let tty = open(&dir, &scratch, &subject, &program, || started = true);
    let mut tty = tty.expect("open the log");
    assert!(started);
    tty.file.limits = Limits { start: 18, end: 10 };
    copy(Level::Info, &format!("log test: outcome {}", dir.display()));
    let block = ["", "log test: one", "  | log test", ""].map(str::to_string);
    copy_block(Level::Debug, &block);
    copy_block(Level::Error, &block[..2]);
    copy_block(Level::Error, &block[..1]);
    copy(Level::Error, "");
    // A message ends the record of the guest's text.
    let mut print = |bytes: &[u8]| {
        tty.write(bytes);
        copy(Level::Warn, "log test: next");
    };
    print(b"lv2(2): \x1b\r\n");
    print(b"part");
    let name = std::fs::read_to_string(dir.join(LATEST_FILE)).expect("read the pointer");
    let name = name.trim_end();
    let run = dir.join(name);
    let (_, label) = name.split_once("Z-").expect("a label");
    let pid = std::process::id();
    assert_eq!(label, format!("in_vfs_log-fw4.93_vfs_log-p{pid}"));
    // The files have the text before the boot ends.
    assert_eq!(
        std::fs::read(run.join(TTY_FILE)).unwrap(),
        b"lv2(2): \x1b\r\npart"
    );
    let report = std::fs::read_to_string(run.join(DEBUG_FILE)).unwrap();
    let lines: Vec<&str> = report.lines().collect();
    assert_eq!(lines[0], "CellGov log, format 3");
    assert_eq!(
        lines[5..8],
        ["title     unknown", "firmware  4.93 <vfs>/log", "---"]
    );
    let mut printed = vec![
        "WARN  log test: held <vfs>/log\n",
        "INFO  log test: outcome <vfs>/log\n",
        "DEBUG log test: one\n",
        "|   | log test\n",
        "ERROR log test: one\n",
        "DEBUG guest: 11 bytes at 0 of TTY.log\n",
        "WARN  log test: next\n",
        "DEBUG guest: 4 bytes at 11 of TTY.log\n",
        "WARN  log test: next\n",
    ];
    assert_eq!(own(&report), printed);
    // An empty line and a block of only empty lines write no record.
    assert!(
        !lines.iter().any(|line| line.ends_with(" ERROR")),
        "{report}"
    );
    let times = times(&report);
    assert!(times.is_sorted(), "{report}");
    // The time counts from the hold, which came before the sleep.
    assert!(times.last() >= Some(&HOLD.as_secs_f64()), "{report}");
    // A held message keeps the time of its print, from before the sleep.
    let time_of = |text: &str| -> f64 {
        let line = report.lines().find(|line| line.contains(text));
        let time = line.and_then(|line| line.get(..12)).expect("a record");
        time.trim().parse().expect("a time")
    };
    let waited = time_of("log test: outcome") - time_of("log test: held");
    assert!(waited >= HOLD.as_secs_f64() / 2.0, "{report}");
    // The first file takes three of these bytes, and an end file the others.
    print(b"past the cap");
    print(b"more text of it");
    printed.extend([
        "DEBUG guest: 12 bytes at 15 of TTY.log\n",
        "WARN  boot log: TTY.log is cut: it holds the first 18 bytes of the guest's text, \
         and the end files hold the last ones\n",
        "WARN  log test: next\n",
        "DEBUG guest: 15 bytes at 27 of TTY.log\n",
        "WARN  boot log: cut: 10 bytes are missing between TTY.log and TTY.end-000000000028.log\n",
        "WARN  log test: next\n",
    ]);
    // A thread of the open compresses the older of the two. After the close,
    // this run could count as the newest ended one.
    let wait = Instant::now();
    let gzip = [old[0].join("TTY.log.gz")];
    while entries(&old[0]) != gzip && wait.elapsed() < LIMIT {
        std::thread::sleep(POLL);
    }
    assert_eq!(entries(&old[0]), gzip);
    assert_eq!(entries(&old[1]), [old[1].join(TTY_FILE)]);
    close(0, false);
    copy(Level::Error, "log test: after");
    let after = std::fs::read_to_string(run.join(DEBUG_FILE)).unwrap();
    assert_eq!(own(&after), printed);
    let brief = std::fs::read_to_string(run.join(REPORT_FILE)).unwrap();
    // The report has the first line of each message, and no `DEBUG`.
    printed.retain(|line| !line.starts_with("DEBUG") && !line.starts_with('|'));
    assert_eq!(own(&brief), printed);
    let files = [
        (REPORT_FILE, brief.as_str()),
        ("TTY.end-000000000028.log", "ore text o"),
        ("TTY.end-000000000038.log", "f it"),
        (TTY_FILE, "lv2(2): \x1b\r\npartpas"),
        (DEBUG_FILE, after.as_str()),
    ];
    assert_eq!(entries(&run), files.map(|(name, _)| run.join(name)));
    for (name, text) in files {
        assert_eq!(std::fs::read_to_string(run.join(name)).unwrap(), text);
    }
}

#[test]
fn a_boot_whose_log_file_the_host_refuses_leaves_no_folder() {
    let scratch = scratch_labeled("boot_log_no_file");
    let now = Start::now();
    // One of the files exists, so the host refuses to create it.
    let folder = RunFolder::create(&scratch, now.date, "t-fw1.00", 1).expect("create the run");
    std::fs::write(folder.path.join(REPORT_FILE), "").expect("write a file");
    let mask = Mask::of_process(&scratch, &[], &CommandLine::default());
    let refused = fill(
        folder,
        mask,
        &Subject::default(),
        &Program::default(),
        &[],
        now,
        show,
    );
    let refused = refused.expect_err("the report file is there");
    assert_eq!(refused.kind(), std::io::ErrorKind::AlreadyExists);
    assert!(entries(&scratch).is_empty());
}

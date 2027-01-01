use cellgov_testkit::scratch::scratch_labeled;

use super::*;

/// The name and the bytes of each file in `run`, sorted by the name.
fn files(run: &Path) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = std::fs::read_dir(run)
        .expect("read the folder")
        .map(|entry| entry.expect("an entry"))
        .map(|entry| {
            let name = entry.file_name().into_string().expect("a name");
            let text = std::fs::read_to_string(entry.path()).expect("read a file");
            (name, text)
        })
        .collect();
    files.sort();
    files
}

fn owned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = files
        .iter()
        .map(|(name, text)| (name.to_string(), text.to_string()));
    owned.collect()
}

#[test]
fn a_log_keeps_its_first_bytes_and_its_last_ones_and_counts_what_is_between() {
    let scratch = scratch_labeled("boot_log_capped");
    let limits = Limits { start: 9, end: 4 };
    let mut file = LogFile::create(&scratch, TTY_FILE, limits).expect("create it");
    let start = "\x1b\x001234567";
    let gap = |bytes, until| Some(Gap { bytes, until });
    // The files stand like this while the boot runs, so a killed boot leaves
    // them.
    type Row<'a> = (&'a str, &'a [(&'a str, &'a str)], Option<Gap>);
    let rows: [Row<'_>; 7] = [
        ("\x1b\x00123", &[("TTY.log", "\x1b\x00123")], None),
        ("4567", &[("TTY.log", start)], None),
        ("", &[("TTY.log", start)], None),
        (
            "8",
            &[("TTY.end-000000000009.log", "8"), ("TTY.log", start)],
            None,
        ),
        (
            "9abcd",
            &[
                ("TTY.end-000000000009.log", "89ab"),
                ("TTY.end-000000000013.log", "cd"),
                ("TTY.log", start),
            ],
            None,
        ),
        (
            "efg",
            &[
                ("TTY.end-000000000013.log", "cdef"),
                ("TTY.end-000000000017.log", "g"),
                ("TTY.log", start),
            ],
            gap(4, 13),
        ),
        // One write can pass more than one end file.
        (
            "hijklmnopqrs",
            &[
                ("TTY.end-000000000025.log", "opqr"),
                ("TTY.end-000000000029.log", "s"),
                ("TTY.log", start),
            ],
            gap(16, 25),
        ),
    ];
    for (text, expected, missing) in rows {
        file.write(text.as_bytes()).expect("write it");
        assert_eq!(files(&scratch), owned(expected), "{text}");
        assert_eq!(file.gap(), missing, "{text}");
        assert_eq!(file.is_cut(), expected.len() > 1, "{text}");
    }
    assert_eq!(file.taken(), 30);
    assert_eq!(
        file.gap().expect("a gap").text(TTY_FILE),
        "boot log: cut: 16 bytes missing between TTY.log and TTY.end-000000000025.log"
    );
}

/// A host that gives these answers to the writes, in order.
struct Host {
    answers: std::vec::IntoIter<io::Result<usize>>,
    took: Vec<u8>,
}

impl Write for Host {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = self.answers.next().expect("one more write")?;
        self.took.extend(&bytes[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A log whose first file, and each later file, the host refuses.
fn refused_log(run: &Path) -> LogFile {
    let path = run.join("read_only");
    std::fs::write(&path, "").expect("write a file");
    LogFile {
        run: run.join("no folder"),
        name: REPORT_FILE,
        limits: Limits { start: 8, end: 8 },
        part: Part {
            file: File::open(&path).expect("open it"),
            taken: 0,
        },
        before: 0,
        start: None,
        ends: VecDeque::new(),
        refused: false,
    }
}

#[test]
fn a_file_that_refuses_bytes_gives_the_error_one_time() {
    let scratch = scratch_labeled("boot_log_refused");
    let mut file = refused_log(&scratch);
    assert!(file.write(b"1").is_err());
    assert!(file.write(b"2").is_ok());
    assert_eq!(file.taken(), 0);

    // The host refuses the first end file.
    let mut file = refused_log(&scratch);
    file.part.taken = 8;
    let refused = file.write(b"1").expect_err("no folder for it");
    assert_eq!(refused.kind(), io::ErrorKind::NotFound);
    assert!(file.write(b"2").is_ok());
    assert!(!file.is_cut());

    // The host takes a write in parts, and an interrupted write goes on.
    let refusals: [(io::Result<usize>, io::ErrorKind); 2] = [
        (Ok(0), io::ErrorKind::WriteZero),
        (
            Err(io::ErrorKind::StorageFull.into()),
            io::ErrorKind::StorageFull,
        ),
    ];
    for (refusal, kind) in refusals {
        let interrupted = Err(io::ErrorKind::Interrupted.into());
        let answers = vec![Ok(1), Ok(2), interrupted, Ok(2), refusal];
        let mut part = Part {
            file: Host {
                answers: answers.into_iter(),
                took: Vec::new(),
            },
            taken: 0,
        };
        part.write(b"123").expect("the host takes it");
        let refused = part.write(b"4567").expect_err("the host refuses it");
        assert_eq!(refused.kind(), kind);
        assert_eq!((part.taken, &part.file.took[..]), (5, &b"12345"[..]));
    }

    let refused_report = || Report {
        file: LogFile {
            name: DEBUG_FILE,
            ..refused_log(&scratch)
        },
        brief: refused_log(&scratch),
        printed: None,
    };
    let long = "a: a text past the cap";
    let mut report = refused_report();
    assert!(report.head("1").is_err());
    assert!(report.head("2").is_ok());
    assert!(report
        .message(Duration::ZERO, Level::Info, long, None)
        .is_ok());

    // The host refuses the record that says where the file is cut.
    let mut report = refused_report();
    let refused = report.message(Duration::ZERO, Level::Info, long, None);
    let refused = refused.expect_err("the host refuses both logs").to_string();
    let named = refused.split_once("; ").expect("two errors");
    assert!(named.0.starts_with("debug.log: "), "{refused}");
    assert!(named.1.starts_with("CellGov.log: "), "{refused}");
    assert!(report
        .message(Duration::ZERO, Level::Info, long, None)
        .is_ok());

    // The host refuses the record of the guest's text.
    let mut report = refused_report();
    report.guest_printed(Duration::ZERO, 0, 3);
    assert!(report
        .message(Duration::ZERO, Level::Info, long, None)
        .is_err());

    // The other log says one time that the host refused the debug log.
    let run = scratch.join("one refused");
    std::fs::create_dir(&run).expect("create a folder");
    let mut report = Report {
        brief: LogFile::create(&run, REPORT_FILE, LIMITS).expect("create it"),
        ..refused_report()
    };
    let refused = report.message(Duration::ZERO, Level::Debug, "a: b", None);
    let refused = refused.expect_err("the host refuses the debug log");
    let written = report.message(Duration::ZERO, Level::Info, "a: c", None);
    assert!(written.is_ok());
    let brief = format!(
        "    0.000000 WARN  {}\n    0.000000 INFO  a: c\n",
        refusal(&refused)
    );
    assert_eq!(files(&run), owned(&[(REPORT_FILE, &brief)]));
}

#[test]
fn an_end_file_that_the_host_does_not_remove_ends_the_log() {
    let scratch = scratch_labeled("boot_log_kept_end");
    let limits = Limits { start: 1, end: 1 };
    let mut file = LogFile::create(&scratch, TTY_FILE, limits).expect("create it");
    file.write(b"012").expect("write it");
    // The host removes no folder in the place of a file.
    let oldest = scratch.join("TTY.end-000000000001.log");
    std::fs::remove_file(&oldest).expect("remove a file");
    std::fs::create_dir(&oldest).expect("create a folder");
    assert!(file.write(b"3").is_err());
    assert!(file.write(b"4").is_ok());
    assert_eq!((file.taken(), file.gap()), (3, None));
    // An end file that the user removed is no refusal.
    std::fs::remove_dir(&oldest).expect("remove a folder");
    file.refused = false;
    file.write(b"3").expect("write it");
    assert_eq!(file.gap(), Some(Gap { bytes: 1, until: 2 }));
}

#[test]
fn the_debug_log_has_one_record_for_the_guests_writes_between_two_messages_and_the_other_log_none()
{
    let scratch = scratch_labeled("boot_log_guest_prints");
    let mut report = Report::create(&scratch, LIMITS).expect("create it");
    for byte in 0..5000 {
        report.guest_printed(Duration::from_micros(byte + 1), byte, 1);
    }
    let at = Duration::from_micros;
    let add = |report: &mut Report, micros, level, text, calls| {
        let added = report.message(at(micros), level, text, calls);
        added.expect("write the record");
    };
    let calls = Some("calls:\n  one");
    add(&mut report, 5001, Level::Info, "a: b", None);
    // A guest can print no bytes.
    report.guest_printed(at(5001), 5000, 0);
    add(&mut report, 5002, Level::Info, "a: c", None);
    report.guest_printed(at(5002), 5000, 7);
    add(&mut report, 5003, Level::Warn, "a: d\n  e", None);
    add(&mut report, 5004, Level::Error, "a: f\n\n  g", calls);
    add(&mut report, 5005, Level::Trace, "a: h", None);
    add(&mut report, 5006, Level::Info, "a: j", calls);
    add(&mut report, 5006, Level::Fatal, "a: i", calls);
    let whole = "    0.000001 DEBUG guest: 5000 bytes at 0 of TTY.log\n    \
                 0.005001 INFO  a: b\n    \
                 0.005002 INFO  a: c\n    \
                 0.005002 DEBUG guest: 7 bytes at 5000 of TTY.log\n    \
                 0.005003 WARN  a: d\n             |   e\n    \
                 0.005004 ERROR a: f\n             |\n             |   g\n             \
                 | calls:\n             |   one\n    \
                 0.005005 TRACE a: h\n    \
                 0.005006 INFO  a: j\n             | calls:\n             |   one\n    \
                 0.005006 FATAL a: i\n             | calls:\n             |   one\n";
    let brief = "    0.005001 INFO  a: b\n    \
                 0.005002 INFO  a: c\n    \
                 0.005003 WARN  a: d (1 more line in debug.log)\n    \
                 0.005004 ERROR a: f (2 more lines in debug.log)\n             \
                 | calls:\n             |   one\n    \
                 0.005006 INFO  a: j\n             | calls:\n             |   one\n    \
                 0.005006 FATAL a: i\n             | calls:\n             |   one\n";
    assert_eq!(
        files(&scratch),
        owned(&[(REPORT_FILE, brief), (DEBUG_FILE, whole)])
    );
}

/// The length of a record of `a: ` and `text` more bytes, with its line end.
const fn record_bytes(text: usize) -> usize {
    "    0.000000 INFO  a: \n".len() + text
}

/// The files of the log with each record.
fn full_log(run: &Path) -> Vec<(String, String)> {
    let mut files = files(run);
    files.retain(|(name, _)| name.starts_with("debug."));
    files
}

#[test]
fn a_cut_report_has_each_record_whole_and_says_what_is_missing() {
    const END: usize = 200;
    let scratch = scratch_labeled("boot_log_report");
    let cap = 2 * record_bytes(3) + record_bytes(0);
    let limits = Limits {
        start: cap as u64,
        end: END as u64,
    };
    let mut report = Report::create(&scratch, limits).expect("create it");
    let mut add = |micros: u64, text: &str| {
        let at = Duration::from_micros(micros);
        let added = report.message(at, Level::Info, &format!("a: {text}"), None);
        added.expect("write the record");
    };
    add(1, "one");
    add(2, "two");
    let whole = "    0.000001 INFO  a: one\n    0.000002 INFO  a: two\n";
    assert_eq!(full_log(&scratch), owned(&[(DEBUG_FILE, whole)]));
    // The first line of this record would fit in the first file.
    add(3, "\n");
    let start = format!("{whole}    0.000003 WARN  boot log: cut: debug.log, limit {cap} bytes\n");
    let ends = [0, 1, 2].map(|end| end_file(DEBUG_FILE, (start.len() + end * END) as u64));
    let third = "    0.000003 INFO  a: \n             |\n";
    assert_eq!(
        full_log(&scratch),
        owned(&[(&ends[0], third), (DEBUG_FILE, &start)])
    );
    // The next two records fill two end files to the last byte.
    let x = "x".repeat(END - third.len() - record_bytes(0));
    let y = "y".repeat(END - record_bytes(0));
    add(4, &x);
    add(5, &y);
    let first = format!("{third}    0.000004 INFO  a: {x}\n");
    let second = format!("    0.000005 INFO  a: {y}\n");
    assert_eq!(
        full_log(&scratch),
        owned(&[
            (&ends[0], &first),
            (&ends[1], &second),
            (DEBUG_FILE, &start)
        ])
    );
    add(6, "stopped");
    let last = format!(
        "    0.000006 WARN  boot log: cut: {END} bytes missing between debug.log and {}\n    \
         0.000006 INFO  a: stopped\n",
        ends[1]
    );
    assert_eq!(
        full_log(&scratch),
        owned(&[(&ends[1], &second), (&ends[2], &last), (DEBUG_FILE, &start)])
    );
    // A record that no end file has room for is whole too.
    let long = "z".repeat(3 * END);
    add(7, &long);
    let (_, newest) = full_log(&scratch).swap_remove(1);
    assert!(newest.ends_with(&format!("    0.000007 INFO  a: {long}\n")));
}

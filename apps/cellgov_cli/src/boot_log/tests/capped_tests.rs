use cellgov_testkit::scratch::scratch_labeled;

use super::*;

#[test]
fn a_capped_file_takes_the_first_bytes_and_says_one_time_that_it_is_cut() {
    let scratch = scratch_labeled("boot_log_capped");
    let path = scratch.join("file");
    let mut file = CappedFile::create(&path, 9).expect("create it");
    assert!(matches!(file.write(b"\x1b\x00123"), Wrote::All));
    // The bytes are on disk while the boot runs.
    assert_eq!(std::fs::read(&path).unwrap(), b"\x1b\x00123");
    assert!(matches!(file.write(b"456"), Wrote::All));
    assert!(matches!(file.write(b""), Wrote::All));
    assert!(matches!(file.write(b"789"), Wrote::Cut));
    assert!(matches!(file.write(b"0"), Wrote::Nothing));
    assert_eq!(std::fs::read(&path).unwrap(), b"\x1b\x001234567");
}

#[test]
fn a_file_that_refuses_bytes_gives_the_error_one_time() {
    let scratch = scratch_labeled("boot_log_refused");
    let path = scratch.join("file");
    std::fs::write(&path, "").expect("write a file");
    let read_only = || CappedFile {
        file: File::open(&path).expect("open it"),
        left: 8,
        ended: false,
    };
    let mut file = read_only();
    assert!(matches!(file.write(b"1"), Wrote::Refused(_)));
    assert!(matches!(file.write(b"2"), Wrote::Nothing));

    let read_only_report = || Report {
        file: read_only(),
        cap: 8,
        tail: None,
    };
    let long = "a: a text past the cap";
    let mut report = read_only_report();
    assert!(report.head("1").is_err());
    assert!(report.head("2").is_ok());
    assert!(report.message(Duration::ZERO, Level::Info, long).is_ok());
    assert!(report.end().is_ok());

    // The host refuses the record that says where the file is cut.
    let mut report = read_only_report();
    assert!(report.message(Duration::ZERO, Level::Info, long).is_err());
    assert!(report.message(Duration::ZERO, Level::Info, long).is_ok());
    assert!(report.end().is_ok());
}

/// The length of a record of `a: ` and `text`, with its line end.
fn record_bytes(text: usize) -> usize {
    "    0.000000 INFO  a: \n".len() + text
}

#[test]
fn a_cut_report_says_where_it_is_cut_and_ends_with_the_last_records() {
    let scratch = scratch_labeled("boot_log_report");
    let path = scratch.join("report");
    let read = || std::fs::read_to_string(&path).unwrap();
    let cap = 2 * record_bytes(3) + record_bytes(0);
    let mut report = Report::create(&path, cap as u64).expect("create it");
    let mut add = |micros: u64, text: &str| {
        let at = Duration::from_micros(micros);
        report.message(at, Level::Info, &format!("a: {text}"))
    };
    add(1, "one").unwrap();
    add(2, "two").unwrap();
    let whole = "    0.000001 INFO  a: one\n    0.000002 INFO  a: two\n";
    assert_eq!(read(), whole);
    // Its first line would fit, and no part of it is in the file.
    add(3, "\n").unwrap();
    let cut =
        format!("{whole}    0.000003 WARN  boot log: cut: this file has a limit of {cap} bytes\n");
    assert_eq!(read(), cut);
    // The last three of these records fill the tail exactly, so the oldest
    // two that wait leave.
    let rest = TAIL_BYTES - record_bytes(7);
    let half = "x".repeat(rest / 2 - record_bytes(0));
    let other = "y".repeat(rest - rest / 2 - record_bytes(0));
    for (micros, text) in [(4, "old"), (5, &half), (6, &other), (7, "stopped")] {
        add(micros, text).unwrap();
    }
    report.end().unwrap();
    let end = format!(
        "{cut}    0.000004 WARN  boot log: cut: 2 records are missing here\n    \
         0.000005 INFO  a: {half}\n    0.000006 INFO  a: {other}\n    \
         0.000007 INFO  a: stopped\n"
    );
    assert!(read() == end);
}

#[test]
fn a_cut_report_that_misses_no_record_does_not_say_that_one_is_missing() {
    let scratch = scratch_labeled("boot_log_report_whole");
    let path = scratch.join("report");
    let mut report = Report::create(&path, 5).expect("create it");
    report.head("head").unwrap();
    report
        .message(Duration::from_secs(1), Level::Error, "a: b\nc")
        .unwrap();
    report.end().unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "head\n    1.000000 WARN  boot log: cut: this file has a limit of 5 bytes\n    \
         1.000000 ERROR a: b\n             | c\n"
    );
}

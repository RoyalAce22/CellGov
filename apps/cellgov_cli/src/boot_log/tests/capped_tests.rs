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

    let mut report = Report {
        file: read_only(),
        cap: 8,
        tail: None,
    };
    assert!(report.line("1").is_err());
    assert!(report.line("2").is_ok());
    assert!(report.end().is_ok());
}

#[test]
fn a_cut_report_says_where_it_is_cut_and_ends_with_the_last_lines() {
    let scratch = scratch_labeled("boot_log_report");
    let path = scratch.join("report");
    let mut report = Report::create(&path, 8).expect("create it");
    report.line("one").unwrap();
    report.line("two").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo\n");
    report.line("three").unwrap();
    let cut = "one\ntwo\n\n-- cut: this file holds the first 8 bytes of the lines --\n";
    assert_eq!(std::fs::read_to_string(&path).unwrap(), cut);
    // The tail gets "three" and then these lines. The last three fill it
    // exactly, with their line ends, so the oldest two leave.
    let half = "x".repeat(TAIL_BYTES / 2 - 5);
    for line in ["old", &half, &half, "stopped"] {
        report.line(line).unwrap();
    }
    report.end().unwrap();
    let end = format!("{cut}-- 2 lines are missing here --\n{half}\n{half}\nstopped\n");
    assert!(std::fs::read_to_string(&path).unwrap() == end);
}

//! Tests that read the version key out of an extracted `dev_flash` tree, and
//! the refusal that quotes what it read.

use super::*;
use crate::scratch_dir::{scratch, ScratchDir};

/// `version.txt` texts the parser accepts, each with the version it reads.
const ACCEPTED: &[(&str, &str)] = &[
    // The padded release field trims to the version a user sees. The
    // second minor digit survives even when it is a zero, and a sub-1.0
    // version keeps one leading zero rather than becoming `.31`.
    ("release:04.9100:", "4.91"),
    ("release:04.9000:", "4.90"),
    ("release:04.0500:", "4.05"),
    ("release:00.3100:", "0.31"),
    ("release:04.0000:", "4.00"),
    // These four fields come off the shipped trees, oldest to newest:
    // the two firmware revisions bundled on the game discs, the
    // standalone update, and the installed one. All four leave the
    // sub-revision digits at zero.
    ("release:01.9400:", "1.94"),
    ("release:02.7600:", "2.76"),
    ("release:04.9200:", "4.92"),
    ("release:04.9300:", "4.93"),
    // A nonzero sub-revision does not reach the displayed version.
    ("release:04.9312:", "4.93"),
    // Only the first delimited field is read.
    ("release:04.9100:\nbuild:12345:\n", "4.91"),
    // The retail 1.02 record has no sub-revision digits. A two-digit
    // minor and its padded form name one store key; the padded halves
    // of 4.90 and 0.31 are rows above.
    ("release:01.02:", "1.02"),
    ("release:01.0200:", "1.02"),
    ("release:04.90:", "4.90"),
    ("release:00.31:", "0.31"),
    // The ends of each digit range, in both minor widths.
    ("release:00.0000:", "0.00"),
    ("release:99.9999:", "99.99"),
    ("release:00.00:", "0.00"),
    ("release:99.99:", "99.99"),
];

/// `version.txt` texts the parser refuses.
const REFUSED: &[&str] = &[
    // An unpadded field is refused rather than reshaped: accepting one of
    // these means guessing which digits the writer dropped.
    "release:4.91:",
    "release:4.9:",
    "release:4.9100:",
    // A field that is not the fixed-width record.
    "",                     // no delimiter at all
    "release",              // one delimiter, no closing one
    "release:04.9100",      // unterminated field
    "release::",            // empty field
    "release:04:",          // no dot
    "release:.3100:",       // no major part
    "release:04.:",         // no minor part
    "release:04.910a:",     // not a digit run
    "release:v04.9100:",    // not a digit run
    "release: 04.9100:",    // padded with spaces rather than zeros
    "release:04.91.00:",    // a second dot leaves the minor part non-numeric
    "release:004.9100:",    // major wider than the record
    "release:04.91000:",    // minor wider than the record
    "release:000000.0000:", // both wider than the record
    // A minor of neither accepted width.
    "release:01.0:",
    "release:01.020:",
    "release:01.02000:",
    "release:01.0a:",
    // The field is located by byte index, so a non-ASCII field has to
    // fail the digit gate rather than reach a slice.
    "release:04.91\u{00e9}:",
    "release:\u{ff10}4.9100:",
    // A well-shaped field under another record name holds some other
    // value. Taking it would name a store entry after a version the
    // firmware never declared.
    "build:04.9100:",
    "\u{00e9}:04.9100:",
    ":04.9100:",
    "Release:04.9100:",
    "release :04.9100:",
    "\u{feff}release:04.9100:",
];

fn write_version_txt(text: &str) -> ScratchDir {
    let dir = scratch();
    let path = version_txt_path(&dir);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    dir
}

#[test]
fn every_accepted_text_reads_as_its_version() {
    assert_eq!(ACCEPTED.len(), 19);
    for &(text, want) in ACCEPTED {
        assert_eq!(
            parse_version_txt(text).as_deref(),
            Some(want),
            "{text:?} must read as {want}"
        );
    }
}

#[test]
fn every_refused_text_yields_no_version() {
    assert_eq!(REFUSED.len(), 29);
    for &text in REFUSED {
        assert_eq!(parse_version_txt(text), None, "must refuse {text:?}");
    }
}

#[test]
fn every_accepted_version_is_a_usable_store_directory_name() {
    assert_eq!(ACCEPTED.len(), 19);
    for &(text, _) in ACCEPTED {
        let v = parse_version_txt(text).unwrap_or_else(|| panic!("must parse {text:?}"));
        assert!(
            crate::store::layout::is_safe_component(&v),
            "{v:?} from {text:?} cannot name a store entry"
        );
    }
}

#[test]
fn the_version_file_is_read_from_the_path_the_console_uses() {
    let dir = scratch();
    let path = version_txt_path(&dir);
    assert!(
        path.ends_with("vsh/etc/version.txt") || path.ends_with("vsh\\etc\\version.txt"),
        "unexpected version path {}",
        path.display()
    );

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "release:04.9100:\n").unwrap();
    assert_eq!(read_version(&dir).unwrap(), "4.91");
}

#[test]
fn the_retail_1_02_version_file_reads_as_its_version() {
    let dir = write_version_txt("release:01.02:\n");
    assert_eq!(read_version(&dir).unwrap(), "1.02");
}

#[test]
fn an_absent_or_unparseable_version_file_is_refused_by_its_own_name() {
    let dir = scratch();
    assert!(matches!(
        read_version(&dir),
        Err(FirmwareInstallError::VersionUnreadable { .. })
    ));

    let path = version_txt_path(&dir);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "no fields here\n").unwrap();
    assert!(matches!(
        read_version(&dir),
        Err(FirmwareInstallError::VersionUnparseable { .. })
    ));
}

#[test]
fn the_refusal_quotes_the_first_line_it_read() {
    let dir = write_version_txt("build:01.02:\r\nrelease:01.02:\n");
    match read_version(&dir) {
        Err(FirmwareInstallError::VersionUnparseable { leading, .. }) => {
            assert_eq!(leading, "build:01.02:");
        }
        other => panic!("expected VersionUnparseable, got {other:?}"),
    }
}

#[test]
fn the_refusal_names_both_accepted_release_shapes() {
    let dir = write_version_txt("release:01.0:\n");
    let rendered = read_version(&dir).unwrap_err().to_string();
    for shape in ["release:<MM>.<mmmm>:", "release:<MM>.<mm>:"] {
        assert!(rendered.contains(shape), "{shape} missing from {rendered}");
    }
}

#[test]
fn a_control_character_in_the_quoted_line_is_escaped_in_the_message() {
    let dir = write_version_txt("\u{feff}release:04.9100:\u{1b}[2J\n");
    let err = read_version(&dir).unwrap_err();
    let rendered = err.to_string();
    assert!(
        rendered.contains(r"\u{feff}release:04.9100:\u{1b}[2J"),
        "{rendered}"
    );
    assert!(!rendered.contains('\u{1b}'), "{rendered:?}");
    assert!(!rendered.contains('\u{feff}'), "{rendered:?}");
}

#[test]
fn a_multibyte_first_line_is_cut_by_character_not_byte() {
    let long = "\u{00e9}".repeat(LEADING_SHOWN * 3);
    let dir = write_version_txt(&long);
    match read_version(&dir) {
        Err(FirmwareInstallError::VersionUnparseable { leading, .. }) => {
            assert_eq!(leading, "\u{00e9}".repeat(LEADING_SHOWN));
        }
        other => panic!("expected VersionUnparseable, got {other:?}"),
    }
}

#[test]
fn the_quoted_first_line_is_cut_to_a_bounded_length() {
    let long = "x".repeat(LEADING_SHOWN * 3);
    let dir = write_version_txt(&long);
    match read_version(&dir) {
        Err(FirmwareInstallError::VersionUnparseable { leading, .. }) => {
            assert_eq!(leading.chars().count(), LEADING_SHOWN);
        }
        other => panic!("expected VersionUnparseable, got {other:?}"),
    }
}

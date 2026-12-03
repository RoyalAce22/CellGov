use super::*;
use crate::peek::PAGE;

/// The capture that read the size of lv1's RAM.
const MU_CAPTURE: &str = "lv1_repository_mu";

/// The directory of the capture `id`, relative to the workspace root
/// with `/` separators, as the bound file records it.
fn source_dir(id: &str) -> String {
    let suite = cellgov_micro_suite::micro_suite!();
    let root = suite
        .dir()
        .ancestors()
        .nth(2)
        .expect("the suite lies two levels under the workspace root");
    suite
        .test_dir(id)
        .unwrap_or_else(|e| panic!("{e}"))
        .strip_prefix(root)
        .expect("the capture lies under the workspace root")
        .to_string_lossy()
        .replace('\\', "/")
}

/// A workspace root that holds the directory `capture`.
fn root_with(capture: &str) -> cellgov_testkit::scratch::ScratchDir {
    let root = cellgov_testkit::scratch::scratch();
    std::fs::create_dir_all(root.join(capture)).expect("capture dir");
    root
}

fn bound(end: u64) -> (cellgov_testkit::scratch::ScratchDir, Lv1RamBound) {
    let root = root_with("tests/micro/ram");
    let text = format!("{LV1_RAM_BOUND_HEADER}\n0x{end:x}\ttests/micro/ram\n");
    let bound = Lv1RamBound::parse(&text, &root).expect("parses");
    (root, bound)
}

#[test]
fn an_lv1_page_is_admitted_only_when_it_lies_wholly_below_the_end_of_ram() {
    let end = 0x1000_0000;
    let (_root, bound) = bound(end);
    let cases: &[(&str, u64, bool)] = &[
        ("the first page", 0, true),
        ("the last page inside", end - PAGE, true),
        ("the first page at the end", end, false),
        ("a page that straddles the end", end - PAGE / 2, false),
        ("a page whose last byte is the end", end - PAGE + 1, false),
        ("a page far above", 0x4_0000_0000, false),
    ];
    assert_eq!(bound.end(), end);
    // A recorded bound outranks the captured pages: a capture names every
    // case page, and the pages above the end are still refused.
    let captured = CapturedLv1Pages::from_addresses(cases.iter().map(|(_, first, _)| *first));
    for (name, first, admitted) in cases {
        let last = first + (PAGE - 1);
        match admit_lv1(Some(&bound), &captured, *first, last) {
            Ok(()) => assert!(admitted, "{name}: admitted"),
            Err(LedgerError::OutsideLv1Ram {
                first: refused_first,
                last: refused_last,
                end: refused_end,
                source_dir,
            }) => {
                assert!(!admitted, "{name}: refused");
                assert_eq!((refused_first, refused_last), (*first, last), "{name}");
                assert_eq!((refused_end, source_dir.as_str()), (end, "tests/micro/ram"));
            }
            Err(other) => panic!("{name}: {other}"),
        }
    }
}

#[test]
fn every_lv1_page_is_refused_while_no_bound_is_recorded() {
    let root = cellgov_testkit::scratch::scratch();
    let loaded = Lv1RamBound::load(&root).expect("an absent record loads");
    assert_eq!(loaded, None);
    let refused = admit_lv1(loaded.as_ref(), &CapturedLv1Pages::default(), 0, PAGE - 1);
    assert!(
        matches!(
            refused,
            Err(LedgerError::NoLv1Bound {
                first: 0,
                last: 0x1ff
            })
        ),
        "{refused:?}"
    );
}

#[test]
fn the_committed_tree_records_the_mu_size_capture_as_the_end_of_lv1_ram() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let loaded = Lv1RamBound::load(&root).expect("the committed tree loads");
    // The bound file's half needs no capture, so it runs first.
    let bound = loaded.as_ref().expect("the committed tree records a bound");
    assert_eq!(bound.source_dir, source_dir(MU_CAPTURE));
    let none = CapturedLv1Pages::default();
    let below = bound.end - PAGE;
    assert_eq!(
        admit_lv1(loaded.as_ref(), &none, below, below + PAGE - 1).ok(),
        Some(())
    );
    let refused = admit_lv1(loaded.as_ref(), &none, bound.end, bound.end + PAGE - 1);
    assert!(
        matches!(refused, Err(LedgerError::OutsideLv1Ram { .. })),
        "{refused:?}"
    );
    // lv1_repository_mu read v1 of lpar 1's mu/1/size node.
    let suite = cellgov_micro_suite::micro_suite!();
    let Some(path) = suite
        .reference_peek(MU_CAPTURE, "node.tsv")
        .unwrap_or_else(|e| panic!("{e}"))
    else {
        // The no-capture return holds only while the reference profile has
        // no peek directory under the capture the record names.
        let reference = suite.reference_profile().expect("a reference profile");
        let peek = root
            .join(&bound.source_dir)
            .join(cellgov_micro_suite::PEEK_DIR)
            .join(&reference);
        assert!(
            !peek.exists(),
            "{} exists but did not resolve",
            peek.display()
        );
        return;
    };
    let node = std::fs::read_to_string(path).expect("the committed capture reads");
    let rows: Vec<Vec<&str>> = node.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(rows.len(), 2, "a header and the size row");
    let v1 = rows[0]
        .iter()
        .position(|n| *n == "v1")
        .expect("a v1 column");
    let end = u64::from_str_radix(rows[1][v1].strip_prefix("0x").expect("0x hex"), 16)
        .expect("hex digits");
    assert_eq!(
        loaded,
        Some(Lv1RamBound {
            end,
            source_dir: source_dir(MU_CAPTURE),
        })
    );
}

#[test]
fn a_present_bound_record_loads_from_the_workspace_root() {
    let root = root_with("tests/micro/ram");
    let text = format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\ttests/micro/ram\n");
    std::fs::write(root.join(LV1_RAM_BOUND), text).expect("record written");
    let loaded = Lv1RamBound::load(&root).expect("the record loads");
    assert_eq!(
        loaded,
        Some(Lv1RamBound {
            end: 0x1000_0000,
            source_dir: "tests/micro/ram".to_string(),
        })
    );
}

#[test]
fn a_bound_record_that_exists_but_does_not_read_is_an_io_error() {
    let root = cellgov_testkit::scratch::scratch();
    std::fs::create_dir_all(root.join(LV1_RAM_BOUND)).expect("a directory in the record's place");
    let loaded = Lv1RamBound::load(&root);
    assert!(matches!(loaded, Err(LedgerError::Io { .. })), "{loaded:?}");
}

#[test]
fn a_bound_record_without_a_committed_source_or_with_a_bad_end_is_refused() {
    let root = root_with("tests/micro/ram");
    std::fs::write(root.join("tests/micro/a_file"), "x").expect("a file beside the capture");
    #[cfg(unix)]
    for name in ["tests/micro/ram ", "tests\\micro\\ram"] {
        std::fs::create_dir_all(root.join(name)).expect("a directory the name gate must refuse");
    }
    let cases: &[(&str, String)] = &[
        (
            "a source that is not a directory",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\ttests/micro/absent\n"),
        ),
        (
            "a source that is a file",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\ttests/micro/a_file\n"),
        ),
        (
            "a row of three fields",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\ttests/micro/ram\textra\n"),
        ),
        (
            "a row of one field",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\n"),
        ),
        (
            "an empty source",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\t\n"),
        ),
        (
            "an end of 0",
            format!("{LV1_RAM_BOUND_HEADER}\n0x0\ttests/micro/ram\n"),
        ),
        (
            "an end that is not hex",
            format!("{LV1_RAM_BOUND_HEADER}\n256MB\ttests/micro/ram\n"),
        ),
        (
            "two rows",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\ttests/micro/ram\n0x20000000\ttests/micro/ram\n"),
        ),
        ("no header", "0x10000000\ttests/micro/ram\n".to_string()),
        (
            "a source that climbs out and back in",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\ttests/micro/ram/../ram\n"),
        ),
        (
            "a source above the workspace root",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\t..\n"),
        ),
        (
            "a source that is the workspace root",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\t.\n"),
        ),
        (
            "an absolute source",
            format!(
                "{LV1_RAM_BOUND_HEADER}\n0x10000000\t{}\n",
                root.join("tests/micro/ram").display()
            ),
        ),
        (
            "a source with a space at its end",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\ttests/micro/ram \n"),
        ),
        (
            "a source with backslash separators",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\ttests\\micro\\ram\n"),
        ),
        (
            "a blank line after the row",
            format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\ttests/micro/ram\n\n"),
        ),
    ];
    for (name, text) in cases {
        let parsed = Lv1RamBound::parse(text, &root);
        assert!(
            matches!(
                parsed,
                Err(LedgerError::Malformed {
                    file: LV1_RAM_BOUND,
                    ..
                })
            ),
            "{name}: {parsed:?}"
        );
    }
}

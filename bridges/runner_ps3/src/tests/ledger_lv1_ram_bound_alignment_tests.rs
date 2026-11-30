use super::*;
use crate::peek::PAGE;

fn parse_end(
    end: u64,
) -> (
    cellgov_testkit::scratch::ScratchDir,
    Result<Lv1RamBound, LedgerError>,
) {
    let root = cellgov_testkit::scratch::scratch();
    std::fs::create_dir_all(root.join("tests/micro/ram")).expect("capture dir");
    let text = format!("{LV1_RAM_BOUND_HEADER}\n0x{end:x}\ttests/micro/ram\n");
    let parsed = Lv1RamBound::parse(&text, &root);
    (root, parsed)
}

#[test]
fn a_bound_record_whose_end_is_not_a_multiple_of_the_peek_page_is_refused() {
    let ends = [
        1,
        PAGE - 1,
        PAGE + 1,
        0x1000_0000 + PAGE / 2,
        0x1000_0000 - 1,
    ];
    for end in ends {
        let (_root, parsed) = parse_end(end);
        assert!(
            matches!(
                parsed,
                Err(LedgerError::Malformed {
                    file: LV1_RAM_BOUND,
                    line: 2,
                    ..
                })
            ),
            "end 0x{end:x}: {parsed:?}"
        );
    }
}

#[test]
fn a_bound_record_whose_end_is_one_peek_page_admits_only_the_first_page() {
    let (_root, parsed) = parse_end(PAGE);
    let bound = parsed.expect("an end of one page parses");
    assert_eq!(bound.end(), PAGE);
    assert_eq!(
        admit_lv1(Some(&bound), &CapturedLv1Pages::default(), 0, PAGE - 1).ok(),
        Some(())
    );
    assert!(
        matches!(
            admit_lv1(Some(&bound), &CapturedLv1Pages::default(), PAGE, 2 * PAGE - 1),
            Err(LedgerError::OutsideLv1Ram { first, end, .. }) if first == PAGE && end == PAGE
        ),
        "the page at the end was admitted"
    );
}

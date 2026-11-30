use super::*;
use crate::peek::PAGE;

fn committed() -> StopList {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    StopList::load(&root).expect("the committed ledger and stop list agree")
}

#[test]
fn the_committed_list_holds_a_banned_row_for_each_usb_controller_region() {
    let banned: Vec<(Space, u64, u64)> = committed()
        .ranges()
        .iter()
        .filter(|r| r.status == Status::Banned)
        .map(|r| (r.space, r.first, r.last))
        .collect();
    assert_eq!(
        banned,
        [
            (Space::Lv1, 0x240_0301_0000, 0x240_0301_ffff),
            (Space::Lv1, 0x240_0381_0000, 0x240_0381_ffff),
            (Space::Lv1, 0x240_0302_0000, 0x240_0302_ffff),
            (Space::Lv1, 0x240_0382_0000, 0x240_0382_ffff),
            (Space::Lv2, 0x8000_0001_0000_1000, 0x8000_0001_0001_0fff),
            (Space::Lv2, 0x8000_0001_0001_1000, 0x8000_0001_0002_0fff),
            (Space::Lv2, 0x8000_0001_0003_1000, 0x8000_0001_0004_0fff),
        ]
    );
}

#[test]
fn a_page_of_a_banned_controller_region_meets_one_banned_row_and_its_neighbours_meet_none() {
    let list = committed();
    let cases: &[(&str, Space, u64, bool)] = &[
        (
            "the companion controller's first page",
            Space::Lv1,
            0x240_0301_0000,
            true,
        ),
        (
            "the companion controller's last page",
            Space::Lv1,
            0x240_0301_fe00,
            true,
        ),
        (
            "the page below the companion controller",
            Space::Lv1,
            0x240_0300_fe00,
            false,
        ),
        (
            "the EHCI controller's first page",
            Space::Lv1,
            0x240_0381_0000,
            true,
        ),
        (
            "the EHCI controller's second page",
            Space::Lv1,
            0x240_0381_0200,
            true,
        ),
        (
            "the page above the second EHCI controller",
            Space::Lv1,
            0x240_0383_0000,
            false,
        ),
        (
            "the kernel's companion controller mapping",
            Space::Lv2,
            0x8000_0001_0000_1000,
            true,
        ),
        (
            "the page below the kernel's companion controller mapping",
            Space::Lv2,
            0x8000_0001_0000_0e00,
            false,
        ),
        (
            "the gap between the two kernel EHCI mappings",
            Space::Lv2,
            0x8000_0001_0002_1000,
            false,
        ),
    ];
    for (name, space, page, banned) in cases {
        let last = page + (PAGE - 1);
        let rows = list
            .ranges()
            .iter()
            .filter(|r| r.status == Status::Banned && r.space == *space)
            .filter(|r| *page <= r.last && r.first <= last)
            .count();
        assert_eq!(rows, usize::from(*banned), "{name}: banned rows");
        let verdict = list.admit(*space, *page, last);
        match (*banned, *space) {
            (true, Space::Lv2) => match verdict {
                Err(LedgerError::Listed { listed, .. }) => {
                    assert_eq!(
                        listed.status,
                        Status::Banned,
                        "{name}: refused by a banned row"
                    );
                }
                other => panic!("{name}: {other:?}"),
            },
            (true, _) => assert!(
                matches!(verdict, Err(LedgerError::Listed { .. })),
                "{name}: {verdict:?}"
            ),
            (false, Space::Lv2) => assert!(verdict.is_ok(), "{name}: {verdict:?}"),
            (false, _) => {}
        }
    }
}

#[test]
fn a_banned_row_parses_and_its_status_must_match_the_ledger() {
    let ledger = "| Call | Status | Evidence |\n| --- | --- | --- |\n\
                  | webMAN `peek.lv1` of 0x1000 to 0x1FFF, a page | banned | a ruling |\n";
    let list = StopList::parse(
        "space\tfirst\tlast\tstatus\nlv1\t0x1000\t0x1fff\tbanned\n",
        ledger,
    )
    .expect("agrees");
    assert_eq!(list.ranges()[0].status, Status::Banned);
    let disagree = StopList::parse(
        "space\tfirst\tlast\tstatus\nlv1\t0x1000\t0x1fff\tsuspected\n",
        ledger,
    );
    assert!(
        matches!(disagree, Err(LedgerError::Disagree { .. })),
        "{disagree:?}"
    );
}

#[test]
fn a_page_over_a_banned_row_is_refused_naming_it_and_a_page_beside_it_is_admitted() {
    let ledger = "| Call | Status | Evidence |\n| --- | --- | --- |\n\
                  | webMAN `peek.lv1` of 0x1000 to 0x1FFF, a page | banned | a ruling |\n";
    let list = StopList::parse(
        "space\tfirst\tlast\tstatus\nlv1\t0x1000\t0x1fff\tbanned\n",
        ledger,
    )
    .expect("agrees");
    match list.admit(Space::Lv1, 0x1000, 0x11ff) {
        Err(LedgerError::Listed { listed, .. }) => assert_eq!(listed, list.ranges()[0]),
        other => panic!("a page over the banned row: {other:?}"),
    }
    let admitted: &[(&str, Space, u64)] = &[
        ("the page below the banned row", Space::Lv1, 0x0e00),
        ("the page above the banned row", Space::Lv1, 0x2000),
        ("the same addresses in the other space", Space::Lv2, 0x1000),
    ];
    for (name, space, first) in admitted {
        let verdict = list.admit(*space, *first, first + (PAGE - 1));
        assert!(verdict.is_ok(), "{name}: {verdict:?}");
    }
    assert_eq!(Status::Banned.to_string(), "banned");
}

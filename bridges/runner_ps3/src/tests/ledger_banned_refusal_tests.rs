use super::*;
use crate::peek::PAGE;

fn committed() -> StopList {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    StopList::load(&root).expect("the committed ledger and stop list agree")
}

/// The range `admit` names for the page at `first`, or `None` when it admits it.
fn named(list: &StopList, space: Space, first: u64) -> Option<StopRange> {
    match list.admit(space, first, first + (PAGE - 1)) {
        Ok(()) => None,
        Err(LedgerError::Listed { listed, .. }) => Some(listed),
        Err(other) => panic!("0x{first:x}: {other}"),
    }
}

#[test]
fn a_page_of_each_banned_lv1_controller_region_above_ram_names_its_banned_row() {
    let list = committed();
    let lv1_rows = |status| -> Vec<StopRange> {
        list.ranges()
            .iter()
            .copied()
            .filter(|r| r.space == Space::Lv1 && r.status == status)
            .collect()
    };
    let banned = lv1_rows(Status::Banned);
    let confirmed = lv1_rows(Status::Confirmed);
    assert_eq!(banned.len(), 4);
    for region in banned {
        // A page that holds a confirmed row is that narrower row's.
        let crashed = confirmed
            .iter()
            .any(|c| region.first <= c.last && c.first <= region.first + (PAGE - 1));
        let first_page = if crashed {
            region.first + PAGE
        } else {
            region.first
        };
        for page in [first_page, region.last + 1 - PAGE] {
            assert_eq!(
                named(&list, Space::Lv1, page),
                Some(region),
                "page 0x{page:x}"
            );
        }
    }
}

#[test]
fn the_ehci_controllers_crashed_page_names_the_confirmed_row_inside_its_banned_region() {
    let list = committed();
    let crashed_page = 0x240_0381_0000;
    let confirmed: Vec<StopRange> = list
        .ranges()
        .iter()
        .copied()
        .filter(|r| r.space == Space::Lv1 && r.status == Status::Confirmed)
        .collect();
    assert_eq!(confirmed.len(), 1);
    let row = confirmed[0];
    assert!(
        row.first <= crashed_page && crashed_page <= row.last,
        "the confirmed row does not hold the crashed page"
    );
    assert!(
        list.ranges().iter().any(|r| r.space == Space::Lv1
            && r.status == Status::Banned
            && r.first <= row.first
            && row.last <= r.last),
        "no banned row holds the confirmed row"
    );
    assert_eq!(named(&list, Space::Lv1, crashed_page), Some(row));
}

#[test]
fn the_narrowest_overlapping_row_is_named_and_a_tie_names_the_first_row() {
    let ledger = "| Call | Status | Evidence |\n| --- | --- | --- |\n\
                  | `peek.lv1` of 0x0 to 0xFFFF | suspected | wide |\n\
                  | `peek.lv1` of 0x1000 to 0x1FFF | banned | narrow |\n\
                  | `peek.lv1` of 0x1000 to 0x1FFF | confirmed | the same width |\n";
    let list = StopList::parse(
        "space\tfirst\tlast\tstatus\n\
         lv1\t0x0\t0xffff\tsuspected\n\
         lv1\t0x1000\t0x1fff\tbanned\n\
         lv1\t0x1000\t0x1fff\tconfirmed\n",
        ledger,
    )
    .expect("agrees");
    assert_eq!(list.ranges().len(), 3);
    assert_eq!(named(&list, Space::Lv1, 0x1000), Some(list.ranges()[1]));
    assert_eq!(named(&list, Space::Lv1, 0x2000), Some(list.ranges()[0]));
}

#[test]
fn a_banned_refusal_names_the_operator_ruling_and_a_crash_refusal_names_the_crash() {
    let refusal = |status| {
        LedgerError::Listed {
            space: Space::Lv1,
            first: 0x1000,
            last: 0x11ff,
            listed: StopRange {
                space: Space::Lv1,
                first: 0x1000,
                last: 0x1fff,
                status,
            },
        }
        .to_string()
    };
    let space = Space::Lv1;
    let page = format!(
        "refused: the {space} page 0x{:016x} to 0x{:016x} overlaps {space} 0x{:016x} to 0x{:016x}",
        0x1000, 0x11ff, 0x1000, 0x1fff
    );
    assert_eq!(
        refusal(Status::Banned),
        format!(
            "{page} (banned), which tests/micro/console_crashes.md bans by an operator \
             ruling, with no crash that names it; peek outside it"
        )
    );
    for (status, word) in [
        (Status::Suspected, "suspected"),
        (Status::Confirmed, "confirmed"),
    ] {
        assert_eq!(
            refusal(status),
            format!(
                "{page} ({word}), which tests/micro/console_crashes.md lists as a range that \
                 took the console down; peek outside it"
            )
        );
    }
}

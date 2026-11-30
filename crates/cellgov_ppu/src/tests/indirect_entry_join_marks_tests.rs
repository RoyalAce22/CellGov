use std::collections::BTreeMap;

use super::constants::{Constants, Marks, Value};
use super::lost::Origins;
use cellgov_ps3_abi::hw::ppu_supervisor::{SPR_HSRR0, SPR_HSRR1, SPR_SRR0, SPR_SRR1};

/// `mtspr spr,rs`.
///
/// [PPC-Book3 p:19 s:3.4] `mtspr` is primary opcode 31 with extended opcode 467, RS in bits 6:10 and the SPR number in bits 11:20 with its halves swapped.
fn mtspr(spr: u16, rs: u8) -> u32 {
    let spr = u32::from(spr);
    (31 << 26) | (u32::from(rs) << 21) | ((spr & 0x1F) << 16) | ((spr >> 5) << 11) | (467 << 1)
}

/// [PPC-Book1 p:81 s:3.3.13] `mtspr` names XER with SPR 1.
const SPR_XER: u16 = 1;

/// [PPC-Book1 p:81 s:3.3.13] `mtspr` names LR with SPR 8.
const SPR_LR: u16 = 8;

/// A path that sets each lost and unheld mark: a lost r3 moved into XER,
/// LR, SRR0, SRR1, HSRR0 and HSRR1, and the LR copy and unheld masks.
fn marked_path() -> Constants {
    let mut path = Constants::default();
    path.marks.lost_gprs.set(3, Some(Origins::of(7)));
    for (at, spr) in [SPR_XER, SPR_LR, SPR_SRR0, SPR_SRR1, SPR_HSRR0, SPR_HSRR1]
        .into_iter()
        .enumerate()
    {
        path.step(4 * at as u64, mtspr(spr, 3));
    }
    path.marks.lr_copies = 1 << 5;
    path.marks.lr_stepped = 1 << 6;
    path.marks.unheld = 1 << 7;
    path
}

#[test]
fn a_join_takes_each_mark_that_the_path_brings() {
    let path = marked_path();
    assert!(path.srr_marks().iter().all(Option::is_some));
    assert!(path.marks.lr_lost.is_some());
    assert_ne!(path.marks.cells, Default::default());
    let mut joined = Marks::default();
    assert!(joined.join(&path));
    let mut entered = Constants::default();
    entered.marks = joined.clone();
    assert_eq!(entered.srr_marks(), path.srr_marks());
    assert_eq!(joined.lost_gprs, path.marks.lost_gprs);
    assert_eq!(joined.lr_lost, path.marks.lr_lost);
    assert_eq!(joined.cells, path.marks.cells);
    assert_eq!((joined.lr_copies, joined.lr_stepped), (1 << 5, 1 << 6));
    assert_eq!(joined.unheld, path.unheld_gprs());
    assert_eq!(joined.unheld, !(1u32 << 3));
    assert!(joined.lr_unknown);
    assert!(!joined.lr_unheld);
}

/// A path with a lost r3 and no other mark.
fn lost_r3() -> Constants {
    let mut path = Constants::default();
    path.marks.lost_gprs.set(3, Some(Origins::of(7)));
    path
}

#[test]
fn a_join_reports_a_change_for_each_mark_that_only_the_new_path_brings() {
    let mut cases: Vec<(&str, Constants, Constants)> =
        vec![("lost r3", Constants::default(), lost_r3())];
    for (name, spr) in [
        ("XER cell", SPR_XER),
        ("LR", SPR_LR),
        ("SRR0", SPR_SRR0),
        ("SRR1", SPR_SRR1),
        ("HSRR0", SPR_HSRR0),
        ("HSRR1", SPR_HSRR1),
    ] {
        let mut path = lost_r3();
        path.step(0, mtspr(spr, 3));
        if spr != SPR_XER {
            // A move into HSRR0 or HSRR1 also marks the SPR cell. Without
            // that mark, the register mark is the only change to report.
            path.marks.cells = Default::default();
        }
        cases.push((name, lost_r3(), path));
    }
    cases.push(("unheld GPRs", lost_r3(), Constants::default()));
    let known_lr = || {
        let mut path = Constants::default();
        path.lr = BTreeMap::from([(0, Value::One(0x100))]);
        path
    };
    let mut unheld_lr = known_lr();
    unheld_lr.marks.lr_unheld = true;
    cases.push(("unheld LR", known_lr(), unheld_lr));
    let mut copies = lost_r3();
    copies.marks.lr_copies = 1 << 5;
    cases.push(("LR copies", lost_r3(), copies));
    let mut stepped = lost_r3();
    stepped.marks.lr_stepped = 1 << 6;
    cases.push(("LR stepped copies", lost_r3(), stepped));
    for (name, first, second) in cases {
        let mut joined = Marks::default();
        joined.join(&first);
        let before = joined.clone();
        assert!(joined.join(&second), "{name}: the join reports no change");
        assert_ne!(joined, before, "{name}: the join changed no mark");
    }
}

#[test]
fn a_join_reads_the_unheld_and_unknown_lr_of_the_path() {
    let mut unknown = Constants::default();
    unknown.lr = BTreeMap::from([(0, Value::One(0x100))]);
    unknown.marks.lr_unknown = true;
    let mut joined = Marks::default();
    joined.join(&unknown);
    assert!(joined.lr_unknown, "an LR that the path marks as unknown");

    let mut joined = Marks::default();
    joined.join(&Constants::default());
    assert!(joined.lr_unheld, "an LR with no constant and no lost mark");

    let mut known = Constants::default();
    known.lr = BTreeMap::from([(0, Value::One(0x100))]);
    let mut joined = Marks::default();
    joined.join(&known);
    assert!(
        !joined.lr_unknown && !joined.lr_unheld,
        "an LR that holds only a constant"
    );
}

#[test]
fn a_second_join_of_the_same_path_changes_no_mark() {
    let path = marked_path();
    let mut joined = Marks::default();
    joined.join(&path);
    let before = joined.clone();
    assert!(!joined.join(&path));
    assert_eq!(joined, before);
}

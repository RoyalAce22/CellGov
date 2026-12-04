//! The state diff names each snapshot field that differs, and the report prints it.

use cellgov_ps3_abi::hw::ppu::{FPR_COUNT, GPR_COUNT, VR_COUNT};
use cellgov_sync::ReservedLine;

use super::{diff_state, format_state_diff, StateDiff};
use crate::differential::PpuStateSnapshot;

const _: () = assert!(FPR_COUNT == GPR_COUNT && VR_COUNT == GPR_COUNT);

fn snapshot(set: impl FnOnce(&mut PpuStateSnapshot)) -> PpuStateSnapshot {
    let mut s = PpuStateSnapshot::zero();
    set(&mut s);
    s
}

fn diff(set: impl FnOnce(&mut StateDiff)) -> StateDiff {
    let mut d = StateDiff::default();
    set(&mut d);
    d
}

#[test]
fn each_differing_snapshot_field_is_named_alone_with_its_expected_side_first() {
    let last = GPR_COUNT - 1;
    let cases: Vec<(&str, PpuStateSnapshot, PpuStateSnapshot, StateDiff)> = vec![
        (
            "gpr",
            snapshot(|s| s.gpr[last] = 0x11),
            snapshot(|s| s.gpr[last] = 0x22),
            diff(|d| d.gpr = vec![(last, 0x11, 0x22)]),
        ),
        (
            "fpr",
            snapshot(|s| s.fpr[last] = 0x33),
            snapshot(|s| s.fpr[last] = 0x44),
            diff(|d| d.fpr = vec![(last, 0x33, 0x44)]),
        ),
        (
            "vr",
            snapshot(|s| s.vr[last] = 0x55),
            snapshot(|s| s.vr[last] = 0x66),
            diff(|d| d.vr = vec![(last, 0x55, 0x66)]),
        ),
        (
            "cr",
            snapshot(|s| s.cr = 1),
            snapshot(|s| s.cr = 2),
            diff(|d| d.cr = Some((1, 2))),
        ),
        (
            "lr",
            snapshot(|s| s.lr = 3),
            snapshot(|s| s.lr = 4),
            diff(|d| d.lr = Some((3, 4))),
        ),
        (
            "ctr",
            snapshot(|s| s.ctr = 5),
            snapshot(|s| s.ctr = 6),
            diff(|d| d.ctr = Some((5, 6))),
        ),
        (
            "xer",
            snapshot(|s| s.xer = 7),
            snapshot(|s| s.xer = 8),
            diff(|d| d.xer = Some((7, 8))),
        ),
        (
            "fpscr",
            snapshot(|s| s.fpscr = 9),
            snapshot(|s| s.fpscr = 10),
            diff(|d| d.fpscr = Some((9, 10))),
        ),
        (
            "vrsave",
            snapshot(|s| s.vrsave = 11),
            snapshot(|s| s.vrsave = 12),
            diff(|d| d.vrsave = Some((11, 12))),
        ),
        (
            "vscr",
            snapshot(|s| s.vscr = 13),
            snapshot(|s| s.vscr = 14),
            diff(|d| d.vscr = Some((13, 14))),
        ),
        (
            "reservation",
            snapshot(|s| s.reservation = Some(ReservedLine::containing(0x1000))),
            snapshot(|s| s.reservation = Some(ReservedLine::containing(0x2080))),
            diff(|d| d.reservation = Some((Some(0x1000), Some(0x2080)))),
        ),
    ];
    assert_eq!(cases.len(), 11, "one case per PpuStateSnapshot field");
    for (field, expected, observed, want) in cases {
        assert_eq!(diff_state(&expected, &observed), want, "field {field}");
    }
}

#[test]
fn equal_snapshots_give_an_empty_diff() {
    let s = snapshot(|s| {
        s.gpr[3] = 0x1234;
        s.vr[7] = 0x5678;
        s.cr = 0x2000_0000;
        s.fpscr = 0x8000;
        s.reservation = Some(ReservedLine::containing(0x4000));
    });
    assert!(diff_state(&s, &s.clone()).is_empty());
}

#[test]
fn the_report_prints_every_field_with_its_label_ending_in_column_ten() {
    let d = StateDiff {
        gpr: vec![(1, 0x1, 0x2)],
        fpr: vec![(2, 0x3, 0x4)],
        vr: vec![(3, 0x5, 0x6)],
        cr: Some((0x7, 0x8)),
        lr: Some((0x9, 0xa)),
        ctr: Some((0xb, 0xc)),
        xer: Some((0xd, 0xe)),
        fpscr: Some((0xf, 0x10)),
        vrsave: Some((0x11, 0x12)),
        vscr: Some((0x13, 0x14)),
        reservation: Some((Some(0x80), None)),
    };
    let want = [
        "  gpr[ 1]: expected 0x0000000000000001, observed 0x0000000000000002",
        "  fpr[ 2]: expected 0x0000000000000003, observed 0x0000000000000004",
        "   vr[ 3]: expected 0x00000000000000000000000000000005, observed 0x00000000000000000000000000000006",
        "       cr: expected 0x00000007, observed 0x00000008",
        "       lr: expected 0x0000000000000009, observed 0x000000000000000a",
        "      ctr: expected 0x000000000000000b, observed 0x000000000000000c",
        "      xer: expected 0x000000000000000d, observed 0x000000000000000e",
        "    fpscr: expected 0x0000000f, observed 0x00000010",
        "   vrsave: expected 0x00000011, observed 0x00000012",
        "     vscr: expected 0x00000013, observed 0x00000014",
        "    rsrvn: expected Some(0x0000000000000080), observed None",
    ]
    .join("\n");
    assert_eq!(format_state_diff(&d), want);
}

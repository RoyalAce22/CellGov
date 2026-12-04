//! lwarx / ldarx / stwcx. / stdcx. reservation semantics, CR0/XER.SO results, and reservation-clearing stores.

use super::*;
use crate::exec::exec_runner::ExecRow;

#[test]
fn ldarx_loads_from_memory() {
    let mut mem = vec![0u8; 0x2000];
    mem[0x1008..0x1010].copy_from_slice(&0xDEAD_BEEF_CAFE_BABEu64.to_be_bytes());
    let mut s = PpuState::new();
    s.set_gpr(3, 0x1000);
    s.set_gpr(4, 0x8);
    let mut effects = Vec::new();
    let result = exec_with_mem(
        &PpuInstruction::Ldarx {
            rt: 5,
            ra: 3,
            rb: 4,
        },
        &mut s,
        0,
        &mem,
        &mut effects,
    );
    assert_eq!(result, ExecuteVerdict::Continue);
    assert_eq!(s.gpr[5], 0xDEAD_BEEF_CAFE_BABE);
}

#[test]
fn stdcx_with_matching_reservation_emits_conditional_store() {
    let mut s = PpuState::new();
    // Pre-seed the reservation the way a prior ldarx at this line would.
    s.set_reservation(Some(ReservedLine::containing(0x1008)));
    s.set_gpr(3, 0x1000);
    s.set_gpr(4, 0x8);
    s.set_gpr(5, 0xDEAD_BEEF_CAFE_BABE);
    let mut effects = Vec::new();
    let result = exec_with_mem(
        &PpuInstruction::Stdcx {
            rs: 5,
            ra: 3,
            rb: 4,
        },
        &mut s,
        0,
        &[0u8; 0x2000],
        &mut effects,
    );
    assert_eq!(result, ExecuteVerdict::Continue);
    assert_eq!(s.cr_field(0), 0b0010);
    assert!(s.reservation().is_none());
    // stdcx must emit ConditionalStore, never a SharedWriteIntent.
    assert_eq!(effects.len(), 1);
    match &effects[0] {
        Effect::ConditionalStore { range, bytes, .. } => {
            assert_eq!(range.start().raw(), 0x1008);
            assert_eq!(range.length(), 8);
            assert_eq!(bytes.bytes(), &0xDEAD_BEEF_CAFE_BABEu64.to_be_bytes());
        }
        other => panic!("expected ConditionalStore, got {other:?}"),
    }
}

#[test]
fn stdcx_without_reservation_fails_silently() {
    let mut s = PpuState::new();
    s.set_gpr(3, 0x1000);
    s.set_gpr(4, 0x8);
    s.set_gpr(5, 0xDEAD_BEEF_CAFE_BABE);
    let mut effects = Vec::new();
    exec_with_mem(
        &PpuInstruction::Stdcx {
            rs: 5,
            ra: 3,
            rb: 4,
        },
        &mut s,
        0,
        &[0u8; 0x2000],
        &mut effects,
    );
    assert_eq!(s.cr_field(0), 0b0000);
    assert!(effects.is_empty());
}

#[test]
fn stwcx_with_reservation_on_different_line_fails() {
    // 128-byte reservation granule: 0x1000 and 0x1080 sit on different lines.
    let mut s = PpuState::new();
    s.set_reservation(Some(ReservedLine::containing(0x1000)));
    s.set_gpr(3, 0x1000);
    s.set_gpr(4, 0x80);
    s.set_gpr(5, 0xDEAD_BEEF);
    let mut effects = Vec::new();
    exec_with_mem(
        &PpuInstruction::Stwcx {
            rs: 5,
            ra: 3,
            rb: 4,
        },
        &mut s,
        0,
        &[0u8; 0x2000],
        &mut effects,
    );
    assert_eq!(s.cr_field(0), 0b0000);
    assert!(effects.is_empty());
    // PowerPC ABI: stwcx retires the reservation even on failure.
    assert!(s.reservation().is_none());
}

#[test]
fn same_unit_store_to_reserved_line_keeps_local_reservation() {
    let mut mem = vec![0u8; 0x2000];
    mem[0x1000..0x1004].copy_from_slice(&0xdeadbeefu32.to_be_bytes());
    let mut s = PpuState::new();
    s.set_gpr(3, 0x1000);
    s.set_gpr(4, 0x0);
    let mut effects = Vec::new();

    exec_with_mem(
        &PpuInstruction::Lwarx {
            rt: 5,
            ra: 3,
            rb: 4,
        },
        &mut s,
        0,
        &mem,
        &mut effects,
    );
    assert_eq!(s.reservation().map(|l| l.addr()), Some(0x1000));

    s.set_gpr(6, 0x1040);
    s.set_gpr(7, 0xAAAA_BBBBu64);
    let mut effects2 = Vec::new();
    exec_with_mem(
        &PpuInstruction::Stw {
            rs: 7,
            ra: 6,
            imm: 0,
        },
        &mut s,
        0,
        &mem,
        &mut effects2,
    );
    assert_eq!(
        s.reservation().map(|l| l.addr()),
        Some(0x1000),
        "the holder's own store leaves its reservation in place"
    );

    s.set_gpr(3, 0x1000);
    s.set_gpr(4, 0x0);
    s.set_gpr(5, 0x5555_6666u64);
    let mut effects3 = Vec::new();
    exec_with_mem(
        &PpuInstruction::Stwcx {
            rs: 5,
            ra: 3,
            rb: 4,
        },
        &mut s,
        0,
        &[0u8; 0x2000],
        &mut effects3,
    );
    assert_eq!(
        s.cr_field(0) & 0b0010,
        0b0010,
        "stwcx succeeds after the holder's own store to the line"
    );
    assert!(
        s.reservation().is_none(),
        "the stwcx itself retires the reservation"
    );
}

#[test]
fn lwarx_sets_local_reservation_and_emits_acquire() {
    let mut mem = vec![0u8; 0x2000];
    mem[0x1040..0x1044].copy_from_slice(&0xDEAD_BEEFu32.to_be_bytes());
    let mut s = PpuState::new();
    s.set_gpr(3, 0x1000);
    s.set_gpr(4, 0x40);
    let mut effects = Vec::new();
    let result = exec_with_mem(
        &PpuInstruction::Lwarx {
            rt: 5,
            ra: 3,
            rb: 4,
        },
        &mut s,
        0,
        &mem,
        &mut effects,
    );
    assert_eq!(result, ExecuteVerdict::Continue);
    assert_eq!(s.gpr[5], 0xDEAD_BEEF);
    // Reservation tracks the enclosing 128-byte line, not the raw EA.
    assert_eq!(
        s.reservation().map(|l| l.addr()),
        Some(0x1000),
        "local reservation must be set to the enclosing line"
    );
    let acquires: Vec<_> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::ReservationAcquire { line_addr, source } => Some((*line_addr, *source)),
            _ => None,
        })
        .collect();
    assert_eq!(acquires, vec![(0x1000, UnitId::new(0))]);
}

#[test]
fn ldarx_sets_local_reservation_and_emits_acquire() {
    let mem = vec![0u8; 0x2000];
    let mut s = PpuState::new();
    s.set_gpr(3, 0x1000);
    s.set_gpr(4, 0x8);
    let mut effects = Vec::new();
    exec_with_mem(
        &PpuInstruction::Ldarx {
            rt: 5,
            ra: 3,
            rb: 4,
        },
        &mut s,
        0,
        &mem,
        &mut effects,
    );
    assert_eq!(s.reservation().map(|l| l.addr()), Some(0x1000));
    assert!(effects.iter().any(|e| matches!(
        e,
        Effect::ReservationAcquire {
            line_addr: 0x1000,
            ..
        }
    )));
}

#[test]
fn stwcx_on_matching_line_retires_local_reservation() {
    let mut s = PpuState::new();
    s.set_reservation(Some(ReservedLine::containing(0x1000)));
    s.set_gpr(3, 0x1000);
    s.set_gpr(4, 0x0);
    s.set_gpr(5, 0xCAFE_BABE);
    let mut effects = Vec::new();
    let result = exec_with_mem(
        &PpuInstruction::Stwcx {
            rs: 5,
            ra: 3,
            rb: 4,
        },
        &mut s,
        0,
        &[0u8; 0x2000],
        &mut effects,
    );
    assert_eq!(result, ExecuteVerdict::Continue);
    assert_eq!(s.cr_field(0), 0b0010);
    assert!(
        s.reservation().is_none(),
        "stwcx must retire the local reservation on success"
    );
}

#[test]
fn stdcx_on_matching_line_retires_local_reservation() {
    let mut s = PpuState::new();
    s.set_reservation(Some(ReservedLine::containing(0x1000)));
    s.set_gpr(3, 0x1000);
    s.set_gpr(4, 0x0);
    s.set_gpr(5, 0xDEAD_BEEF_CAFE_BABE);
    let mut effects = Vec::new();
    exec_with_mem(
        &PpuInstruction::Stdcx {
            rs: 5,
            ra: 3,
            rb: 4,
        },
        &mut s,
        0,
        &[0u8; 0x2000],
        &mut effects,
    );
    assert!(s.reservation().is_none());
}

/// One width of the reservation pair: its load-and-reserve and its conditional store.
#[derive(Clone, Copy)]
struct Width {
    /// The access size in bytes.
    bytes: u64,
    load: fn(u8, u8, u8) -> PpuInstruction,
    store: fn(u8, u8, u8) -> PpuInstruction,
    load_count: fn(&PpuState) -> u64,
    store_count: fn(&PpuState) -> u64,
}

/// The word pair (lwarx, stwcx.) and the doubleword pair (ldarx, stdcx.).
fn widths() -> [Width; 2] {
    [
        Width {
            bytes: 4,
            load: |rt, ra, rb| PpuInstruction::Lwarx { rt, ra, rb },
            store: |rs, ra, rb| PpuInstruction::Stwcx { rs, ra, rb },
            load_count: |s| s.lwarx_executed,
            store_count: |s| s.stwcx_executed,
        },
        Width {
            bytes: 8,
            load: |rt, ra, rb| PpuInstruction::Ldarx { rt, ra, rb },
            store: |rs, ra, rb| PpuInstruction::Stdcx { rs, ra, rb },
            load_count: |s| s.ldarx_executed,
            store_count: |s| s.stdcx_executed,
        },
    ]
}

#[test]
fn reservation_load_increments_counter_on_each_execution() {
    let mem = vec![0u8; 0x2000];
    for w in widths() {
        let row = ExecRow::new(
            "reservation load counter",
            (w.load)(5, 3, 4),
            &[(3, 0x1000), (4, 0x40)],
        );
        let mut s = row.seeded_state();
        let mut effects = Vec::new();
        assert_eq!((w.load_count)(&s), 0, "{}", row.label());
        for run in 1..=2 {
            let verdict = row.run_with_mem(&mut s, &mem, &mut effects);
            assert_eq!(verdict, ExecuteVerdict::Continue, "{}", row.label());
            assert_eq!((w.load_count)(&s), run, "{} run {run}", row.label());
        }
    }
}

#[test]
fn conditional_store_increments_counter_on_each_execution() {
    let mem = [0u8; 0x2000];
    for w in widths() {
        let row = ExecRow::new(
            "conditional store counter",
            (w.store)(5, 3, 4),
            &[(3, 0x1000), (4, 0x0), (5, 0xCAFE_BABE_DEAD_BEEF)],
        );
        let mut s = row.seeded_state();
        s.set_reservation(Some(ReservedLine::containing(0x1000)));
        let mut effects = Vec::new();
        assert_eq!((w.store_count)(&s), 0, "{}", row.label());
        // The first run succeeds and the second fails: the counter counts
        // executions, not successful conditional stores.
        for run in 1..=2 {
            let verdict = row.run_with_mem(&mut s, &mem, &mut effects);
            assert_eq!(verdict, ExecuteVerdict::Continue, "{}", row.label());
            let eq = if run == 1 { 0b0010 } else { 0b0000 };
            assert_eq!(s.cr_field(0) & 0b0010, eq, "{} run {run}", row.label());
            assert_eq!((w.store_count)(&s), run, "{} run {run}", row.label());
        }
    }
}

#[test]
fn stvx_over_the_reserved_line_keeps_the_holders_reservation() {
    let mut s = PpuState::new();
    s.set_gpr(1, 0x1000);
    s.set_gpr(8, 0);
    s.set_vr(0, 0u128);
    s.set_reservation(Some(ReservedLine::containing(0x1000)));
    let mut effects = Vec::new();
    exec_with_mem(
        &PpuInstruction::Stvx {
            vs: 0,
            ra: 1,
            rb: 8,
        },
        &mut s,
        0,
        &[0u8; 0x2000],
        &mut effects,
    );
    assert_eq!(
        s.reservation().map(|l| l.addr()),
        Some(0x1000),
        "the holder's own stvx leaves its reservation in place"
    );
}

#[test]
fn stfd_over_the_reserved_line_keeps_the_holders_reservation() {
    let mut s = PpuState::new();
    s.set_gpr(1, 0x1000);
    s.set_fpr(5, 0xDEAD_BEEF_CAFE_F00Du64);
    s.set_reservation(Some(ReservedLine::containing(0x1000)));
    let mut effects = Vec::new();
    exec_with_mem(
        &PpuInstruction::Stfd {
            frs: 5,
            ra: 1,
            imm: 0,
        },
        &mut s,
        0,
        &[0u8; 0x2000],
        &mut effects,
    );
    assert_eq!(
        s.reservation().map(|l| l.addr()),
        Some(0x1000),
        "the holder's own stfd leaves its reservation in place"
    );
}

/// A conditional-store row: the state before the run and the CR0 field that the run records.
struct ConditionalStoreCase {
    name: &'static str,
    /// The address whose line the unit holds reserved before the run.
    reserved: Option<u64>,
    cr0_before: u8,
    xer_so: bool,
    cr0: u8,
}

/// Each row stores to 0x1008, which is aligned for both widths and lies on line 0x1000.
const CONDITIONAL_STORE_CASES: &[ConditionalStoreCase] = &[
    ConditionalStoreCase {
        name: "success propagates XER[SO] into CR0",
        reserved: Some(0x1008),
        cr0_before: 0b0000,
        xer_so: true,
        cr0: 0b0011,
    },
    ConditionalStoreCase {
        name: "failure propagates XER[SO] into CR0",
        reserved: None,
        cr0_before: 0b0000,
        xer_so: true,
        cr0: 0b0001,
    },
    ConditionalStoreCase {
        name: "failure with no reservation clears EQ",
        reserved: None,
        cr0_before: 0b0010,
        xer_so: false,
        cr0: 0b0000,
    },
    ConditionalStoreCase {
        name: "success clears CR0 LT and GT",
        reserved: Some(0x1000),
        cr0_before: 0b1100,
        xer_so: false,
        cr0: 0b0010,
    },
    ConditionalStoreCase {
        name: "failure clears CR0 LT and GT",
        reserved: None,
        cr0_before: 0b1100,
        xer_so: false,
        cr0: 0b0000,
    },
    ConditionalStoreCase {
        name: "reservation on another line fails",
        reserved: Some(0x2000),
        cr0_before: 0b0000,
        xer_so: false,
        cr0: 0b0000,
    },
];

#[test]
fn conditional_store_records_cr0_and_retires_the_reservation() {
    // [PPC-Book2 p:25 s:3.3.2 Atomic Update Primitives] stwcx
    // CR0 = 0b00 || n || XER[SO]. The store overwrites the whole field
    // and retires the reservation on success and on failure.
    let mem = [0u8; 0x2000];
    for case in CONDITIONAL_STORE_CASES {
        for w in widths() {
            let row = ExecRow::new(
                case.name,
                (w.store)(5, 3, 4),
                &[(3, 0x1000), (4, 0x8), (5, 0xDEAD_BEEF_CAFE_BABE)],
            );
            let mut s = row.seeded_state();
            s.set_cr_field(0, case.cr0_before);
            s.set_reservation(case.reserved.map(ReservedLine::containing));
            // XER[OV] set also sets the sticky XER[SO].
            s.set_xer_ov(case.xer_so);
            let mut effects = Vec::new();
            let verdict = row.run_with_mem(&mut s, &mem, &mut effects);
            assert_eq!(verdict, ExecuteVerdict::Continue, "{}", row.label());
            assert_eq!(s.cr_field(0), case.cr0, "{}", row.label());
            assert!(s.reservation().is_none(), "{}", row.label());
        }
    }
}

#[test]
fn misaligned_reservation_load_raises_alignment_fault() {
    let mem = [0u8; 0x2000];
    for w in widths() {
        for offset in [1, w.bytes / 2] {
            let gprs = [(3, 0x1000), (4, offset)];
            let row = ExecRow::new("misaligned reservation load", (w.load)(5, 3, 4), &gprs);
            let mut s = row.seeded_state();
            let mut effects = Vec::new();
            let verdict = row.run_with_mem(&mut s, &mem, &mut effects);
            assert_eq!(
                verdict,
                ExecuteVerdict::Fault(PpuFault::alignment(0x1000 + offset, false)),
                "{}",
                row.label()
            );
            assert!(s.reservation().is_none(), "{}", row.label());
            assert!(effects.is_empty(), "{}", row.label());
        }
    }
}

#[test]
fn misaligned_conditional_store_raises_alignment_fault() {
    let mem = [0u8; 0x2000];
    for w in widths() {
        for offset in [1, w.bytes / 2] {
            let gprs = [(3, 0x1000), (4, offset), (5, 0)];
            let row = ExecRow::new("misaligned conditional store", (w.store)(5, 3, 4), &gprs);
            let mut s = row.seeded_state();
            s.set_reservation(Some(ReservedLine::containing(0x1000)));
            let mut effects = Vec::new();
            let verdict = row.run_with_mem(&mut s, &mem, &mut effects);
            assert_eq!(
                verdict,
                ExecuteVerdict::Fault(PpuFault::alignment(0x1000 + offset, true)),
                "{}",
                row.label()
            );
            // The fault returns early: CR0, the reservation and the effects stay as they were.
            assert_eq!(s.cr_field(0), 0b0000, "{}", row.label());
            assert_eq!(
                s.reservation().map(|l| l.addr()),
                Some(0x1000),
                "{}",
                row.label()
            );
            assert!(effects.is_empty(), "{}", row.label());
        }
    }
}

/// A conditional store must not drain the plain-store buffer: a
/// mid-batch flush would discard entries a later same-batch load
/// still forwards from, and would commit the conditional store out
/// of program order with them.
#[test]
fn stwcx_does_not_drain_plain_stores_mid_batch() {
    let mem = vec![0u8; 0x2000];
    let views = [cellgov_mem::RegionView::plain(0, &mem)];
    let mut s = PpuState::new();
    let mut effects = Vec::new();
    let mut store_buf = StoreBuffer::new();

    // Plain store: stw r5 -> 0x1100 (buffered + one SharedWriteIntent).
    s.set_gpr(3, 0x1100);
    s.set_gpr(5, 0x1122_3344);
    let v = execute(
        &PpuInstruction::Stw {
            rs: 5,
            ra: 3,
            imm: 0,
        },
        &mut s,
        uid(),
        &views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v, ExecuteVerdict::Continue);
    assert_eq!(store_buf.len(), 1);

    // lwarx / stwcx pair on a different line succeeds.
    s.set_gpr(6, 0x1008);
    s.set_gpr(7, 0);
    s.set_gpr(8, 0xCAFE);
    let v = execute(
        &PpuInstruction::Lwarx {
            rt: 9,
            ra: 6,
            rb: 7,
        },
        &mut s,
        uid(),
        &views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v, ExecuteVerdict::Continue);
    let v = execute(
        &PpuInstruction::Stwcx {
            rs: 8,
            ra: 6,
            rb: 7,
        },
        &mut s,
        uid(),
        &views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v, ExecuteVerdict::Continue);
    assert_eq!(s.cr_field(0), 0b0010, "stwcx must succeed");

    // The plain entry must still forward to a same-batch reload.
    s.set_gpr(10, 0x1100);
    let v = execute(
        &PpuInstruction::Lwz {
            rt: 11,
            ra: 10,
            imm: 0,
        },
        &mut s,
        uid(),
        &views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v, ExecuteVerdict::Continue);
    assert_eq!(
        s.gpr[11], 0x1122_3344,
        "reload must forward the buffered plain store; memory still holds zeros"
    );

    // Stores emit only at the end-of-batch flush, so any write effect
    // mid-batch is proof the buffer was drained early.
    assert!(
        !effects.iter().any(|e| matches!(
            e,
            Effect::SharedWriteIntent { .. } | Effect::ConditionalStore { .. }
        )),
        "no write may be emitted mid-batch: {effects:?}"
    );
    assert_eq!(store_buf.len(), 2, "plain entry and conditional entry");
}

/// Doubleword twin of
/// [`stwcx_does_not_drain_plain_stores_mid_batch`].
#[test]
fn stdcx_does_not_drain_plain_stores_mid_batch() {
    let mem = vec![0u8; 0x2000];
    let views = [cellgov_mem::RegionView::plain(0, &mem)];
    let mut s = PpuState::new();
    let mut effects = Vec::new();
    let mut store_buf = StoreBuffer::new();

    s.set_gpr(3, 0x1100);
    s.set_gpr(5, 0x1122_3344_5566_7788);
    let v = execute(
        &PpuInstruction::Std {
            rs: 5,
            ra: 3,
            imm: 0,
        },
        &mut s,
        uid(),
        &views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v, ExecuteVerdict::Continue);

    s.set_gpr(6, 0x1008);
    s.set_gpr(7, 0);
    s.set_gpr(8, 0xCAFE);
    let v = execute(
        &PpuInstruction::Ldarx {
            rt: 9,
            ra: 6,
            rb: 7,
        },
        &mut s,
        uid(),
        &views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v, ExecuteVerdict::Continue);
    let v = execute(
        &PpuInstruction::Stdcx {
            rs: 8,
            ra: 6,
            rb: 7,
        },
        &mut s,
        uid(),
        &views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v, ExecuteVerdict::Continue);
    assert_eq!(s.cr_field(0), 0b0010, "stdcx must succeed");

    s.set_gpr(10, 0x1100);
    let v = execute(
        &PpuInstruction::Ld {
            rt: 11,
            ra: 10,
            imm: 0,
        },
        &mut s,
        uid(),
        &views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v, ExecuteVerdict::Continue);
    assert_eq!(s.gpr[11], 0x1122_3344_5566_7788);

    assert!(
        !effects.iter().any(|e| matches!(
            e,
            Effect::SharedWriteIntent { .. } | Effect::ConditionalStore { .. }
        )),
        "no write may be emitted mid-batch: {effects:?}"
    );
    assert_eq!(store_buf.len(), 2, "plain entry and conditional entry");
}

//! The window a `sync` closes an L2 congruence class for after two `dcbf`
//! of modified lines in it ([`close_flushed_classes`]).
//!
//! A store miss takes the class before the window starts only when the
//! class's second such `dcbf` is the last `dcbf` before the `sync`. In
//! the `ppu_issue_store_class_race` capture, the pair of store misses runs
//! fast after a flush of A, B, A' and slow after A, A', B. That holds
//! however many `dcbf` came before the pair.

use super::{class_busy_until, close_flushed_classes, note_sync_flush};
use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The cycle the `sync` releases the instructions after it.
const BACK: u64 = 1000;

/// Two lines of L2 congruence class 0, 64 KB apart.
const A: u64 = 0;
const A2: u64 = 0x1_0000;

/// A line of class 1.
const B: u64 = 0x80;

/// Six modified lines of classes 2 to 7, one each.
const OTHERS: [(u64, bool); 6] = [
    (0x100, true),
    (0x180, true),
    (0x200, true),
    (0x280, true),
    (0x300, true),
    (0x380, true),
];

/// The `from` and `until` of the class 0 record that a `sync` at [`BACK`]
/// keeps, or `None` if it keeps none.
///
/// Each flush is a real address and a flag that is true when a store
/// modified the line.
fn class_zero(flushes: &[(u64, bool)]) -> Option<(u64, u64)> {
    let mut timing = PpeTiming::new();
    for &(ra, modified) in flushes {
        note_sync_flush(&mut timing.tables, ra, modified);
    }
    close_flushed_classes(&mut timing.tables, BACK);
    let mut records = timing.tables.class_busy.iter();
    let record = records.find(|r| r.until != 0 && r.class == 0)?;
    Some((record.from, record.until))
}

fn after_others(tail: &[(u64, bool)]) -> Vec<(u64, bool)> {
    let mut flushes = OTHERS.to_vec();
    flushes.extend_from_slice(tail);
    flushes
}

#[test]
fn a_store_miss_takes_the_class_first_only_when_its_second_flush_is_the_last_before_the_sync() {
    let until = BACK + k::PPU_DCBF_CLASS_PAIR_BUSY_CYCLES;
    let race = BACK + k::PPU_DCBF_CLASS_PAIR_RACE_CYCLES;
    // Each row: the flushes before the sync, and class 0's record.
    let rows = [
        (vec![(A, false), (A2, true)], None),
        (vec![(A, true), (A2, false)], None),
        (vec![(A, true), (A2, true)], Some((race, until))),
        (vec![(A, true), (B, true), (A2, true)], Some((race, until))),
        (vec![(A, true), (A2, true), (B, true)], Some((BACK, until))),
        (after_others(&[(A, true), (A2, true)]), Some((race, until))),
        // The flush of B keeps no entry, and is still the last one.
        (
            after_others(&[(A, true), (A2, true), (B, true)]),
            Some((BACK, until)),
        ),
    ];
    for (flushes, record) in rows {
        assert_eq!(
            class_zero(&flushes),
            record,
            "after a flush of {flushes:x?}"
        );
    }
}

/// Only a `sync` closes the classes of the `dcbf` before it. In the
/// `ppu_issue_store_class_barrier_kind` capture, a flush of A, A' and B
/// then stores to them cost 160 more cycles per iteration behind a `sync`
/// than behind an `lwsync`, an `eieio` or nothing.
#[test]
fn only_a_sync_closes_the_class_of_a_flushed_pair() {
    let barriers = [
        (I::Sync { l: 0 }, true),
        (I::Sync { l: 1 }, false),
        (I::Eieio, false),
        (I::Isync, false),
    ];
    for (barrier, closes) in barriers {
        let mut timing = PpeTiming::new();
        note_sync_flush(&mut timing.tables, A, true);
        note_sync_flush(&mut timing.tables, A2, true);
        note_sync_flush(&mut timing.tables, B, true);
        let (ops, n) = classify(&barrier, &PpuState::new());
        timing.retire_instruction(0x1000, &ops[..n], 0x1004);
        let closed = timing.tables.class_busy.iter().any(|r| r.until != 0);
        assert_eq!(closed, closes, "after {barrier:?}");
    }
}

#[test]
fn a_store_miss_finds_the_record_of_its_class_that_still_holds_and_not_one_ending_at_its_issue() {
    let mut timing = PpeTiming::new();
    // Two records of class 0: one that ends at the store miss's issue, and
    // one that holds past it.
    for (record, until) in timing.tables.class_busy[..2].iter_mut().zip([100, 500]) {
        record.class = 0;
        record.from = 0;
        record.until = until;
    }
    assert_eq!(class_busy_until(&mut timing.tables, A, 100), 500);
}

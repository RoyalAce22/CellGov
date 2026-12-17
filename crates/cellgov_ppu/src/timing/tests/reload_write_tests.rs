//! A reload writes its line into the L1 when its data returns. Until
//! then, the line that a touch's reload will evict stays in the L1.
//!
//! [CBE-Handbook p:137 s:6.1.3.7] The DCache tag array is updated after the reload is written to the DCache.

use super::{Caches, Level, Operand, LINE_CYCLES};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// A line no test loads before it starts, in L1 set 0.
const LINE_A: u64 = 0x100_0000;
/// The bytes between two lines in one L1 set.
const SET_STRIDE: u64 = k::PPU_L1D_SETS as u64 * k::PPU_CACHE_LINE_BYTES;
/// Cycles that outlast a reload from memory and the hold it puts on its
/// L1 set.
const SETTLED: u64 = k::PPU_MEMORY_LOAD_USE_CYCLES + k::PPU_LOAD_MISS_ENTRY_REUSE_CYCLES + 1;

/// The lines of `LINE_A`'s L1 set that each pass touches.
const REVISITED: u64 = 8;
/// Cycles between the starts of two passes: the reloads of one pass
/// return before the next pass starts.
const PASS: u64 = (REVISITED + 1) * SETTLED;

fn at(ea: u64) -> Operand {
    Operand::untranslated(ea, 8)
}

/// Line `i` of `LINE_A`'s L1 set.
const fn in_set(i: u64) -> u64 {
    LINE_A + i * SET_STRIDE
}

/// Caches whose set of `LINE_A` holds its first 4 lines, loaded one at a
/// time, and a cycle after the last reload returns. The tree's next
/// victim is line 0.
fn full_set() -> (Caches, u64) {
    let mut caches = Caches::new();
    let mut t = 0;
    for i in 0..k::PPU_L1D_WAYS as u64 {
        caches.load_queued(t, at(in_set(i)), false);
        t += SETTLED;
    }
    (caches, t)
}

/// A touch of a fifth line of the set at cycle `t`.
fn touch_fifth(caches: &mut Caches, t: u64) {
    caches.touch(t, in_set(4), Some(in_set(4)));
}

/// A load of a fifth line of the set at cycle `t`.
fn load_fifth(caches: &mut Caches, t: u64) {
    caches.load_queued(t, at(in_set(4)), false);
}

/// The `ppu_issue_set_retention` capture: a chain of loads of 4 lines of
/// a set misses about 5 times a pass after a load of a fifth line, and
/// about 2 times after a touch of it.
#[test]
fn a_victim_line_leaves_the_l1_when_a_load_reload_queues_or_a_touch_reload_writes() {
    type Fifth = fn(&mut Caches, u64);
    let rows: [(&str, Fifth, Level); 2] = [
        ("load", load_fifth, Level::L2),
        ("touch", touch_fifth, Level::L1),
    ];
    for (who, fifth, before_return) in rows {
        let (mut early, t) = full_set();
        fifth(&mut early, t);
        let mut late = early.clone();
        assert_eq!(
            early.load_queued(t + 1, at(in_set(0)), false).0,
            before_return,
            "{who}: line 0 before the reload returns",
        );
        assert_eq!(
            late.load_queued(t + SETTLED, at(in_set(0)), false).0,
            Level::L2,
            "{who}: line 0 after the reload returns",
        );
    }
}

/// The requests that the `REVISITED` touches of the last of `passes`
/// passes send. Each pass ends in a load of a new line in the set.
fn requests_in_last_pass(passes: u64) -> u64 {
    let mut caches = Caches::new();
    let mut sent = 0;
    for p in 0..passes {
        let start = p * PASS;
        sent = 0;
        for i in 0..REVISITED {
            let before = caches.touch_free();
            caches.touch(start + i, in_set(i), Some(in_set(i)));
            sent += u64::from(caches.touch_free() != before);
        }
        caches.load_queued(start + REVISITED, at(in_set(REVISITED + 1 + p)), false);
    }
    sent
}

/// In the `ppu_issue_touch_reload` capture, loop 3 costs a load about
/// what 5 touch reloads in the load's set cost. The integration test
/// `console_ppu_issue_touch_revisit` checks the cycles against it.
#[test]
fn eight_touches_that_revisit_the_same_lines_of_one_l1_set_send_five_requests() {
    for passes in 2..=4 {
        assert_eq!(requests_in_last_pass(passes), 5, "after {passes} passes");
    }
}

/// Line `j` of the lines outside `LINE_A`'s L1 set, from 1 up. The lines
/// fill sets 1 to 63 in turn, and then the next line of each set.
const fn other_set(j: u64) -> u64 {
    let other_sets = k::PPU_L1D_SETS as u64 - 1;
    let (round, set) = ((j - 1) / other_sets, (j - 1) % other_sets + 1);
    LINE_A + (REVISITED + 1 + round) * SET_STRIDE + set * k::PPU_CACHE_LINE_BYTES
}

/// Where a load of line 0 of a full set finds it, after a touch of a
/// fifth line in the set and `others` touches of lines in other sets.
fn victim_after(others: u64) -> Level {
    let (mut caches, t) = full_set();
    caches.touch(t, in_set(4), Some(in_set(4)));
    for j in 1..=others {
        let line = other_set(j);
        caches.touch(t + j, line, Some(line));
    }
    caches.load_queued(t + others + 1, at(in_set(0)), false).0
}

#[test]
fn a_reload_past_the_tables_size_writes_the_first_returning_line_at_once() {
    assert_eq!(victim_after(LINE_CYCLES as u64 - 1), Level::L1);
    assert_eq!(victim_after(LINE_CYCLES as u64), Level::L2);
}

#[test]
fn a_full_reload_table_writes_the_reload_that_returns_first_not_the_oldest() {
    let (mut caches, t) = full_set();
    let from_l2 = other_set(1);
    caches.store(t, at(from_l2));
    caches.touch(t, in_set(4), Some(in_set(4)));
    caches.touch(t + 1, from_l2, Some(from_l2));
    assert!(caches.arrival(t + 1, at(from_l2)) < caches.arrival(t + 1, at(in_set(4))));
    for j in 2..=LINE_CYCLES as u64 {
        let line = other_set(j);
        caches.touch(t + j, line, Some(line));
    }
    let load = t + LINE_CYCLES as u64 + 1;
    assert_eq!(caches.load_queued(load, at(in_set(0)), false).0, Level::L1);
}

/// [CBE-Handbook p:138 s:6.1.3.10] The copy at the other congruence class is invalidated, and then the data comes in from the L2.
#[test]
fn a_miss_through_an_alias_drops_the_other_class_copy_before_its_reload_returns() {
    let mut caches = Caches::new();
    caches.load_queued(0, at(LINE_A), false);
    let alias = Operand {
        ea: LINE_A + SET_STRIDE / 2,
        ..at(LINE_A)
    };
    assert_eq!(caches.load_queued(SETTLED, alias, false).0, Level::L2);
    assert_eq!(
        caches.load_queued(SETTLED + 1, at(LINE_A), false).0,
        Level::L2
    );
}

//! A touch that finds the touch queue full holds the thread, and takes
//! its request at its turn. The next load waits as long after it issues
//! as the last such touch's turn came after its hold.
//!
//! The evidence is the `ppu_issue_touch_run` and
//! `ppu_issue_touch_run_loads` captures, which the doc of
//! [`k::PPU_TOUCH_FULL_INTERVAL_CYCLES`] describes, and the
//! `ppu_issue_touch_run_distance` capture, which the doc of
//! [`Caches::touch_wait`] describes.

use super::{Caches, Operand, Touched};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The first of the touched lines. No test reaches a line before it
/// starts.
const FIRST: u64 = 0x100_0000;

/// The cycle the first touch runs. Each later touch runs a cycle later.
const T: u64 = 10;

/// Line `j` of a run of touches, each from memory in an L1 set of its own.
const fn line(j: u64) -> u64 {
    FIRST + j * k::PPU_CACHE_LINE_BYTES
}

/// The results of touches of lines 0 to `count - 1`, one a cycle, and
/// the cycle line 0 arrives.
fn run(count: u64) -> (Caches, Vec<Touched>, u64) {
    let mut caches = Caches::new();
    let touched: Vec<Touched> = (0..count)
        .map(|j| caches.touch_after(T + j, line(j), Some(line(j)), 0))
        .collect();
    let first = caches.arrival(T, Operand::untranslated(line(0), 8));
    (caches, touched, first)
}

#[test]
fn a_touch_past_a_full_queue_holds_until_the_first_line_and_the_next_one_the_full_interval_more() {
    let entries = k::PPU_TOUCH_QUEUE_ENTRIES as u64;
    let (_, touched, first) = run(entries + 2);
    assert_eq!(touched.len() as u64, entries + 2);
    for (j, t) in touched.iter().take(k::PPU_TOUCH_QUEUE_ENTRIES).enumerate() {
        assert_eq!(t.held, T + j as u64, "touch {j} finds a free entry");
    }
    let ninth = touched[k::PPU_TOUCH_QUEUE_ENTRIES];
    let tenth = touched[k::PPU_TOUCH_QUEUE_ENTRIES + 1];
    assert_eq!(ninth.held, first);
    assert_eq!(tenth.held, first + k::PPU_TOUCH_FULL_INTERVAL_CYCLES);
}

#[test]
fn a_touch_past_a_full_queue_takes_its_request_at_its_turn() {
    let entries = k::PPU_TOUCH_QUEUE_ENTRIES as u64;
    let (_, touched, _) = run(entries + 2);
    let turn = |j: u64| T + j * k::PPU_TOUCH_INTERVAL_CYCLES;
    let tenth = touched[k::PPU_TOUCH_QUEUE_ENTRIES + 1];
    assert!(tenth.held < turn(entries + 1));
    assert_eq!(tenth.accepted, turn(entries + 1));
}

#[test]
fn a_touch_that_finds_a_free_entry_again_holds_nothing_and_ends_the_full_interval() {
    let entries = k::PPU_TOUCH_QUEUE_ENTRIES as u64;
    let (mut caches, _, _) = run(entries + 2);
    let late = caches.touch_free() + 10 * k::PPU_MEMORY_LOAD_USE_CYCLES;
    let after = caches.touch_after(late, line(entries + 2), Some(line(entries + 2)), 0);
    assert_eq!(after.held, late);
    assert_eq!(after.accepted, late);
    assert_eq!(
        caches.touch_wait(late),
        late,
        "the touch leaves the next load nothing that the full run owed"
    );
    for j in 1..entries {
        let l = line(entries + 2 + j);
        caches.touch_after(late + j, l, Some(l), 0);
    }
    let first = caches.arrival(late, Operand::untranslated(line(entries + 2), 8));
    let l = line(2 * entries + 2);
    let full_again = caches.touch_after(late + entries, l, Some(l), 0);
    assert_eq!(
        full_again.held, first,
        "the first full touch of a new run waits for its line"
    );
}

#[test]
fn a_load_long_after_a_full_touch_queue_waits_from_its_issue_what_the_last_touch_owed_once() {
    let entries = k::PPU_TOUCH_QUEUE_ENTRIES as u64;
    let (mut caches, touched, _) = run(entries + 2);
    let last = touched[k::PPU_TOUCH_QUEUE_ENTRIES + 1];
    let owed = last.accepted - last.held;
    assert!(owed > 0, "the last touch takes its request after its hold");
    let late = last.accepted + 100 * k::PPU_MEMORY_LOAD_USE_CYCLES;
    assert_eq!(caches.touch_wait(late), late + owed);
    assert_eq!(
        caches.touch_wait(late + 1),
        late + 1,
        "the first load paid it"
    );
}

#[test]
fn a_load_long_after_a_run_with_at_most_one_full_touch_waits_for_nothing() {
    let entries = k::PPU_TOUCH_QUEUE_ENTRIES as u64;
    for count in [entries, entries + 1] {
        let (mut caches, touched, _) = run(count);
        let last = touched[count as usize - 1];
        let late = last.accepted + 100 * k::PPU_MEMORY_LOAD_USE_CYCLES;
        assert_eq!(caches.touch_wait(late), late, "a run of {count} touches");
    }
}

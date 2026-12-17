//! A load or a touch of a line from memory waits for a read-and-claim
//! machine of the L2. A line the L2 holds waits for none.

use super::{Caches, Level, Operand, Touched};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// A line no test reaches before it starts.
const LINE: u64 = 0x100_0000;

/// The cycle each access runs.
const T: u64 = 10;

/// The first cycle a machine is free, well after [`T`].
const FREE: u64 = 500;

/// Caches whose L2 holds [`LINE`] when `held` is true. The L1 holds no
/// line.
fn caches(held: bool) -> Caches {
    let mut caches = Caches::new();
    if held {
        caches.store(0, Operand::untranslated(LINE, 4));
    }
    caches
}

#[test]
fn a_touch_from_memory_sends_its_request_when_a_machine_is_free() {
    // Each row: whether the L2 holds the line, the touch's result and the
    // cycle its line arrives.
    let rows = [
        (
            false,
            Touched {
                accepted: T,
                held: T,
                fetch: Some(FREE),
            },
            FREE + k::PPU_MEMORY_LOAD_USE_CYCLES,
        ),
        (
            true,
            Touched {
                accepted: T,
                held: T,
                fetch: None,
            },
            T + k::PPU_L2_LOAD_USE_CYCLES,
        ),
    ];
    for (held, touched, arrives) in rows {
        let mut caches = caches(held);
        assert_eq!(caches.touch_after(T, LINE, Some(LINE), FREE), touched);
        assert_eq!(
            caches.arrival(T, Operand::untranslated(LINE, 4)),
            arrives,
            "the L2 holds the line: {held}",
        );
    }
}

/// The lines of `count` touches, each from memory in an L1 set of its
/// own, none of them [`LINE`]'s set.
fn touched_lines(count: u64) -> impl Iterator<Item = u64> {
    (1..=count).map(|j| LINE + 0x1_0000 + j * k::PPU_CACHE_LINE_BYTES)
}

#[test]
fn a_load_that_misses_the_l1_waits_for_the_turn_of_the_last_touch_that_sent_a_request() {
    // Each row: the cycle of the load, and whether the touches' turns still
    // lie past it.
    let rows = [(T + 8, true), (u64::MAX / 2, false)];
    for (load_at, waits) in rows {
        let mut caches = caches(true);
        for (j, line) in touched_lines(8).enumerate() {
            caches.touch(T + j as u64, line, Some(line));
        }
        let turns_end = caches.touch_free();
        let (level, goes) = caches.load_after(load_at, Operand::untranslated(LINE, 4), false, 0);
        assert_eq!(level, Level::L2);
        if waits {
            assert!(
                load_at < goes && goes <= turns_end,
                "the load at {load_at} goes at {goes}, the touches' turns end at {turns_end}",
            );
        } else {
            assert_eq!(goes, 0, "the load at {load_at} waits for no turn");
        }
    }
}

#[test]
fn a_load_from_memory_goes_when_a_machine_is_free() {
    let rows = [(false, (Level::Memory, FREE)), (true, (Level::L2, 0))];
    for (held, result) in rows {
        let mut caches = caches(held);
        assert_eq!(
            caches.load_after(T, Operand::untranslated(LINE, 4), false, FREE),
            result,
            "the L2 holds the line: {held}",
        );
    }
}

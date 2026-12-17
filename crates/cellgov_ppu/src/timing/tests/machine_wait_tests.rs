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
                fetch: Some(FREE),
            },
            FREE + k::PPU_MEMORY_LOAD_USE_CYCLES,
        ),
        (
            true,
            Touched {
                accepted: T,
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

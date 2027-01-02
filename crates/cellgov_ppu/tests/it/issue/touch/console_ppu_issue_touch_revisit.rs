//! CellGov's PPU timing against loop 3 of the `ppu_issue_touch_reload` console capture.
//!
//! In CellGov, three of the eight touches hit lines from the preceding
//! pass. A touch checks L1 before the outstanding reloads complete.
//!
//! Facts: `hw.ppu_storage.l1_data_cache.reload_tag_update`.

use crate::console_ppu_issue_touch_reload::{
    assert_within, cellgov_cycles, console_cycles, console_words, IN_ORDER_CHASE_GAP,
};

/// The loop that touches the same 8 lines on each pass through a set.
const REVISIT: usize = 3;

#[test]
fn eight_touches_that_revisit_the_same_lines_of_the_loads_l1_set_delay_it_within_the_chase_spread()
{
    let w = console_words();
    assert_within(
        REVISIT,
        cellgov_cycles(REVISIT),
        console_cycles(&w, REVISIT),
        IN_ORDER_CHASE_GAP,
    );
}

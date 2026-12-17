//! The L2 store queue gives the L2 one request at a time, first in, first
//! out, and a request on the line of the one before it goes with that
//! request.
//!
//! [CBE-Handbook p:144 s:6.1.5.7] the L2 store queue unloads first in, first out.

use super::{own_full, send_l2_request};
use crate::timing::PpeTiming;
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The real address of a line no other row shares.
const LINE: u64 = 0x100_0000;
/// The cycles each request holds the L2 store queue.
const CYCLES: u64 = k::PPU_L2_REQUEST_CYCLES;
/// The cycle the first request is ready.
const FIRST: u64 = 100;

#[test]
fn a_request_on_the_line_of_the_one_before_it_goes_with_it_when_it_is_ready_before_the_l2_takes_it()
{
    let mut timing = PpeTiming::new();
    let first = send_l2_request(&mut timing.tables, FIRST, LINE, CYCLES);
    assert_eq!(first, FIRST);
    let same_line = send_l2_request(&mut timing.tables, FIRST - 5, LINE + 8, CYCLES);
    assert_eq!(same_line, FIRST);
    assert_eq!(
        timing.tables.l2_request_free,
        FIRST + CYCLES,
        "the request that goes along holds the queue no longer"
    );
}

#[test]
fn a_request_on_another_line_starts_when_the_request_before_it_ends() {
    let mut timing = PpeTiming::new();
    send_l2_request(&mut timing.tables, FIRST, LINE, CYCLES);
    let other_line = send_l2_request(
        &mut timing.tables,
        FIRST - 5,
        LINE + k::PPU_CACHE_LINE_BYTES,
        CYCLES,
    );
    assert_eq!(other_line, FIRST + CYCLES);
}

#[test]
fn a_request_on_the_line_of_the_one_before_it_starts_after_it_when_it_is_ready_later() {
    let mut timing = PpeTiming::new();
    send_l2_request(&mut timing.tables, FIRST, LINE, CYCLES);
    let later = send_l2_request(&mut timing.tables, FIRST + CYCLES + 5, LINE + 8, CYCLES);
    assert_eq!(later, FIRST + CYCLES + 5);
}

#[test]
fn own_tasks_keep_every_machine_busy_only_while_each_ends_after_the_cycle() {
    let at = 50;
    let mut timing = PpeTiming::new();
    timing.tables.rc_free = [at + 1; k::PPU_L2_RC_MACHINES];
    assert!(own_full(&timing.tables, at), "every machine ends after at");
    timing.tables.rc_free[2] = at;
    assert!(
        !own_full(&timing.tables, at),
        "a machine that ends at the cycle is free"
    );
}

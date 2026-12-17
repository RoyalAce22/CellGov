//! CellGov's PPU timing against the `ppu_issue_load_cross_hold` console
//! capture. Each loop picks a new line of a buffer every pass, runs one
//! load of 8 bytes at byte 28 of the line (across the 32-byte sector at
//! 32) or at byte 24 (in one sector), then 128 independent `addi`. The
//! line comes from memory in loops 0 to 3, 10 and 11, and from the L2 in
//! loops 4 to 9:
//!
//! - loops 0 to 1 and 4 to 5: a `dcbt` of the line just before the load;
//! - loops 2 to 3 and 6 to 7: no touch;
//! - loops 8 to 11: an `std` to bytes 24 to 31 of the line just before
//!   the load.
//!
//! An integer load across a sector that misses the L1 holds the
//! instructions after it until its data arrives and they refetch.
//! [CBE-Handbook p:730 s:A.1.3.2] such a load is split into microcode and
//! merged into one register. A load that finds its line already on its
//! way from a touch holds them as one that starts the trip does. A load
//! that a store forwards to holds them too, though CellGov gives it less
//! than the console does.

use crate::console_ppu_issue_timing::{
    assert_known_differences, assert_loops_within_band, replay_warmed_for, Replay, Seed, Side,
};
use crate::console_ppu_issue_touch_set_forms::{console_cycles, console_words};
use crate::console_ppu_issue_touch_set_pressure::{looped, CONFLICT, MEM_RING};
use cellgov_ps3_abi::hw::ppu_issue::PPU_SECTOR_CROSS_LOAD_CYCLES;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_load_cross_hold";

/// The loops the capture times.
const LOOPS: usize = 12;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x504C_4348;

/// `rlwinm r10, r23, 0, 9, 24; add r10, r10, r21`: r10 at a line of the
/// 8 MB buffer, which no cache holds.
const MEMORY_LINE: [u32; 2] = [0x56ea_0270, 0x7d4a_aa14];
/// `rlwinm r10, r23, 0, 14, 24; add r10, r10, r20`: r10 at a line of the
/// 256 KB buffer, which the L2 holds and the L1 does not.
const L2_LINE: [u32; 2] = [0x56ea_03b0, 0x7d4a_a214];
/// `dcbt 0, r10`.
const TOUCH: u32 = 0x7c00_522c;
/// `std r6, 24(r10)`: bytes 24 to 31.
const STORE: u32 = 0xf8ca_0018;
/// `ld r5, 28(r10)`: bytes 28 to 35, across a sector.
const SPLIT: u32 = 0xe8aa_001c;
/// `ld r5, 24(r10)`: bytes 24 to 31, in one sector.
const WHOLE: u32 = 0xe8aa_0018;
/// `addi r24, r24, 1` to `addi r27, r27, 1`.
const ADDS: [u32; 4] = [0x3b18_0001, 0x3b39_0001, 0x3b5a_0001, 0x3b7b_0001];
/// `addi r23, r23, 4736`: 37 lines on.
const NEXT_LINE: u32 = 0x3af7_1280;

/// Both buffers, their base registers, the store's data, and the pass
/// counter. The rings only map the buffers.
const SEEDS: &[Seed] = &[
    Seed::Ring(30, CONFLICT, 256 * 1024, false),
    Seed::Ring(31, MEM_RING, 8 * 1024 * 1024, false),
    Seed::Gpr(20, CONFLICT),
    Seed::Gpr(21, MEM_RING),
    Seed::Gpr(6, 0x0102_0304_0506_0708),
    Seed::Gpr(23, 0),
];

/// [`SEEDS`] without the memory buffer, for a loop on the L2 buffer. The
/// replay's memory then ends at the L2 buffer, and its long warm runs
/// within the test budget.
const L2_SEEDS: &[Seed] = &[
    Seed::Ring(30, CONFLICT, 256 * 1024, false),
    Seed::Gpr(20, CONFLICT),
    Seed::Gpr(6, 0x0102_0304_0506_0708),
    Seed::Gpr(23, 0),
];

/// Loop `k`'s body, in the probe's order.
fn body(k: usize) -> Vec<u32> {
    let (line, before): (&[u32], &[u32]) = match k {
        0 | 1 => (&MEMORY_LINE, &[TOUCH]),
        2 | 3 => (&MEMORY_LINE, &[]),
        4 | 5 => (&L2_LINE, &[TOUCH]),
        6 | 7 => (&L2_LINE, &[]),
        8 | 9 => (&L2_LINE, &[STORE]),
        _ => (&MEMORY_LINE, &[STORE]),
    };
    let load = if k.is_multiple_of(2) { SPLIT } else { WHOLE };
    [
        line.to_vec(),
        before.to_vec(),
        vec![load],
        ADDS.repeat(32),
        vec![NEXT_LINE],
    ]
    .concat()
}

/// The passes that warm a replay of loop `k`. The L2 buffer comes round
/// after 2048 passes, so a loop on it needs those and a few more before
/// every line is in the L2. Every line of the memory buffer is new.
fn warm_passes(k: usize) -> u64 {
    match k {
        4..=9 => 2056,
        _ => 264,
    }
}

/// The passes a replay times after its warm passes.
const TIMED_PASSES: u64 = 8;

/// CellGov's cycles a pass for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let r = Replay {
        loop_index: k,
        words: looped(&body(k)),
        seeds: if (4..=9).contains(&k) {
            L2_SEEDS
        } else {
            SEEDS
        },
    };
    replay_warmed_for(&r, warm_passes(k), TIMED_PASSES).expect("the loop replays")
}

/// The largest share of the console's figure that CellGov's cost of the
/// sector may differ by.
const SECTOR_GAP: f64 = 0.10;

/// Asserts that the sector costs CellGov, in the loop of the split load
/// less its loop of the whole load, within [`SECTOR_GAP`] of what it
/// costs the console. A pair is `(split loop, whole loop)`.
fn assert_sector_costs(pairs: &[(usize, usize)]) {
    assert!(!pairs.is_empty(), "the check has no loop pairs");
    let w = console_words(PROBE, LOOPS, DONE);
    for &(split, whole) in pairs {
        let console = console_cycles(&w, split) - console_cycles(&w, whole);
        let cellgov = cellgov_cycles(split) - cellgov_cycles(whole);
        assert!(
            (cellgov - console).abs() <= SECTOR_GAP * console,
            "loops {split} and {whole}: the sector costs {cellgov:.2} cycles in CellGov, \
             {console:.2} on the console, more than {SECTOR_GAP} of it apart",
        );
    }
}

#[test]
fn a_sector_crossing_load_of_a_line_in_flight_holds_the_instructions_after_it_for_the_line() {
    // The touch of a memory line leaves the line in flight, so the load
    // finds it in the L1 before its data arrives. On the console the
    // sector then costs a load far more than it costs one that hits,
    // because the instructions after the load wait for the line.
    let w = console_words(PROBE, LOOPS, DONE);
    let sector = PPU_SECTOR_CROSS_LOAD_CYCLES as f64;
    let console = console_cycles(&w, 0) - console_cycles(&w, 1);
    assert!(
        console > 4.0 * sector,
        "console: the sector costs a load of a line in flight from memory {console:.2} cycles, \
         no more than 4 times the {sector} it costs a load that hits",
    );
    // Loops 0 and 1 are the line in flight from memory; 4 and 5, from the
    // L2.
    assert_sector_costs(&[(0, 1), (4, 5)]);
}

#[test]
fn a_sector_crossing_load_of_a_line_the_l1_does_not_hold_costs_what_the_console_charges() {
    // Loops 2 and 3 are the line from memory; 6 and 7, from the L2.
    assert_sector_costs(&[(2, 3), (6, 7)]);
}

/// Asserts that the sector costs a load a store forwards to more than 1.5
/// times its own cost, on the console and in CellGov. The store forwards
/// to the load: the load reads bytes 28 to 31 that the store wrote. A
/// pair is `(split loop, whole loop)`.
fn assert_forwarded_sector_holds(pairs: &[(usize, usize)]) {
    assert!(!pairs.is_empty(), "the check has no loop pairs");
    let w = console_words(PROBE, LOOPS, DONE);
    let sector = PPU_SECTOR_CROSS_LOAD_CYCLES as f64;
    for &(split, whole) in pairs {
        for (who, cost) in [
            (
                "console",
                console_cycles(&w, split) - console_cycles(&w, whole),
            ),
            ("CellGov", cellgov_cycles(split) - cellgov_cycles(whole)),
        ] {
            assert!(
                cost > 1.5 * sector,
                "{who}: loops {split} and {whole}: the sector costs a forwarded load {cost:.2} \
                 cycles, no more than 1.5 times the {sector} it costs a load that hits",
            );
        }
    }
}

// The two pairs take a test each: together they leave the test budget.
#[test]
fn a_store_forwarded_sector_crossing_load_of_an_l2_line_holds_the_instructions_after_it() {
    assert_forwarded_sector_holds(&[(8, 9)]);
}

#[test]
fn a_store_forwarded_sector_crossing_load_of_a_memory_line_holds_the_instructions_after_it() {
    assert_forwarded_sector_holds(&[(10, 11)]);
}

/// The largest share of the console's figure that a loop the model holds
/// may differ by.
const BAND: f64 = 0.20;

#[test]
fn a_forwarded_load_of_a_memory_line_or_across_a_sector_takes_the_console_longer_than_cellgov() {
    // On the console a forwarded load of a line from memory pays the
    // line's whole trip, and a forwarded load across a sector from the L2
    // pays 100 cycles more than the model gives. CellGov gives a load
    // forwarded from a store to a memory line the cost of one forwarded
    // from the L2.
    let w = console_words(PROBE, LOOPS, DONE);
    assert_known_differences(
        [(8, Side::Under), (10, Side::Under), (11, Side::Under)],
        BAND,
        cellgov_cycles,
        |k| console_cycles(&w, k),
    );
}

#[test]
fn a_load_in_one_sector_that_a_store_forwards_to_from_the_l2_comes_within_the_band_of_the_console()
{
    let w = console_words(PROBE, LOOPS, DONE);
    assert_loops_within_band([9], BAND, cellgov_cycles, |k| console_cycles(&w, k));
}

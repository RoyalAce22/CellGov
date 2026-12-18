//! CellGov's PPU timing against the `ppu_issue_derat_store_drain` console
//! capture. Each loop runs sixteen `li`, one store to a site, the advance
//! to the next site, and a drain: an `mfvscr` that opens the loop, or an
//! `mffs` that closes it. Each pair of loops does the same store, first
//! in a 4 KB block that the data ERAT does not hold, then in a block that
//! it holds:
//!
//! - loops 1 and 2: `std`, then `mfvscr`;
//! - loops 3 and 4: `stfd`, then `mfvscr`;
//! - loops 5 and 6: `std`, then `mffs`;
//! - loops 7 and 8: `stfd`, then `mffs`;
//! - loops 10 and 11: `std`, then `sync`;
//! - loops 12 and 13: `stfd`, then `sync`.
//!
//! The tests assert what the ERAT miss adds to the `mfvscr` and `sync`
//! pairs, name what it adds to the `mffs` pairs, which CellGov adds too
//! little to, and hold every loop but the `mffs` ones within a tenth of
//! the console's cycles.

use crate::console_ppu_issue_timing::{replay_beside_for, Replay, Seed, Sibling};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_derat_store_drain";

/// The loops the capture times.
const LOOPS: usize = 14;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_4453;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 14;

/// `mfvscr v3`.
const MFVSCR: u32 = 0x1060_0604;
/// `mffs f0`.
const MFFS: u32 = 0xfc00_048e;
/// `sync`.
const SYNC: u32 = 0x7c00_04ac;
/// `li r3,1` to `li r10,1`, twice.
const LI: [u32; 16] = [
    0x3860_0001,
    0x3880_0001,
    0x38a0_0001,
    0x38c0_0001,
    0x38e0_0001,
    0x3900_0001,
    0x3920_0001,
    0x3940_0001,
    0x3860_0001,
    0x3880_0001,
    0x38a0_0001,
    0x38c0_0001,
    0x38e0_0001,
    0x3900_0001,
    0x3920_0001,
    0x3940_0001,
];
/// `addis r20,r20,2`, `rlwinm r20,r20,0,13,31`: the next M site.
const AM: [u32; 2] = [0x3e94_0002, 0x5694_037e];
/// `addi r26,r26,8192`, `rlwinm r26,r26,0,17,31`: the next J site.
const AJ: [u32; 2] = [0x3b5a_2000, 0x575a_047e];
/// `stdx r14,r21,r20`, `stdx r14,r23,r26`.
const STD_M: u32 = 0x7dd5_a12a;
const STD_J: u32 = 0x7dd7_d12a;
/// `stfdx f14,r21,r20`, `stfdx f14,r23,r26`.
const STFD_M: u32 = 0x7dd5_a5ae;
const STFD_J: u32 = 0x7dd7_d5ae;

/// The loop bodies, before the `bdnz`.
fn body(k: usize) -> Vec<u32> {
    let site = |store: u32, advance: [u32; 2]| [&[store][..], &advance].concat();
    let (first, rest): (&[u32], Vec<u32>) = match k {
        0 => (&[MFVSCR], [&LI[..], &AM].concat()),
        1 => (&[MFVSCR], [&LI[..], &site(STD_M, AM)].concat()),
        2 => (&[MFVSCR], [&LI[..], &site(STD_J, AJ)].concat()),
        3 => (&[MFVSCR], [&LI[..], &site(STFD_M, AM)].concat()),
        4 => (&[MFVSCR], [&LI[..], &site(STFD_J, AJ)].concat()),
        5 => (&[], [&LI[..], &site(STD_M, AM), &[MFFS]].concat()),
        6 => (&[], [&LI[..], &site(STD_J, AJ), &[MFFS]].concat()),
        7 => (&[], [&LI[..], &site(STFD_M, AM), &[MFFS]].concat()),
        8 => (&[], [&LI[..], &site(STFD_J, AJ), &[MFFS]].concat()),
        9 => (&[MFVSCR], [&LI[..], &AJ].concat()),
        10 => (&[], [&LI[..], &site(STD_M, AM), &[SYNC]].concat()),
        11 => (&[], [&LI[..], &site(STD_J, AJ), &[SYNC]].concat()),
        12 => (&[], [&LI[..], &site(STFD_M, AM), &[SYNC]].concat()),
        13 => (&[], [&LI[..], &site(STFD_J, AJ), &[SYNC]].concat()),
        _ => unreachable!("the probe times {LOOPS} loops"),
    };
    let mut words = [first, &rest].concat();
    words.push(0x4200_0000 | ((4 * words.len() as u32).wrapping_neg() & 0xfffc));
    words
}

/// Where the replay places the probe's buffers, each 64 KB aligned.
const M: u64 = 0x100_0000;
const J: u64 = 0x108_0000;

const SEEDS: &[Seed] = &[
    Seed::Gpr(20, 12 * 1024),
    Seed::Gpr(21, M),
    Seed::Gpr(23, J),
    Seed::Gpr(26, 4 * 1024),
    // Sizes the replay's memory past the buffer of J lines.
    Seed::Ring(31, J + 0x1_0000, 128, false),
];

/// No sibling: the loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// The iterations that each replay times. The same number of iterations
/// runs first, to warm the caches.
const ITERATIONS: u64 = 64;

/// The console's payload as big-endian words.
fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * LOOPS + 4));
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words[2 * LOOPS + 3], DONE, "the probe wrote every word");
    assert_eq!(
        (words[2 * LOOPS + 1], words[2 * LOOPS + 2]),
        (9, u64::from(ITERATIONS_LOG2))
    );
    assert_eq!(words[2 * LOOPS], 0, "both buffers are 64 KB aligned");
    words
}

/// Loop `k`'s fastest run, in core cycles per iteration.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// CellGov's cycles per iteration for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let r = Replay {
        loop_index: k,
        words: Box::leak(body(k).into_boxed_slice()),
        seeds: SEEDS,
    };
    replay_beside_for(&r, 0, &ALONE, ITERATIONS).expect("the loop replays")
}

/// The most cycles by which what an ERAT miss adds to CellGov's pass may
/// differ from what it adds to the console's.
const ADDED_GAP: f64 = 5.0;

#[test]
fn a_store_s_erat_miss_adds_as_much_to_an_mfvscr_or_a_sync_after_it_as_on_the_console() {
    let w = console_words();
    // An `stfd`'s data path runs beside its translation, so the miss adds
    // 5 and 2 cycles after it, against 25 and 24 after an `std`.
    for (miss, hit) in [(1, 2), (3, 4), (10, 11), (12, 13)] {
        let cellgov = cellgov_cycles(miss) - cellgov_cycles(hit);
        let console = console_cycles(&w, miss) - console_cycles(&w, hit);
        assert!(
            (cellgov - console).abs() <= ADDED_GAP,
            "loops {miss} and {hit}: the ERAT miss adds {cellgov:.2} cycles to CellGov's \
             pass and {console:.2} to the console's, more than {ADDED_GAP} apart",
        );
    }
}

/// The fewest cycles by which what CellGov's pass adds for an `mffs` after a
/// store that misses the ERAT must fall short of what the console's adds.
const MFFS_SHORT_BY: f64 = ADDED_GAP;

#[test]
fn an_mffs_after_a_store_that_misses_the_erat_waits_longer_on_the_console_than_in_cellgov() {
    let w = console_words();
    // The model's known difference: an `mffs` takes the store's dispatch
    // stall and no wait for its data. On the console the miss adds 24
    // cycles after an `std` and 20 after an `stfd`.
    for (miss, hit) in [(5, 6), (7, 8)] {
        let cellgov = cellgov_cycles(miss) - cellgov_cycles(hit);
        let console = console_cycles(&w, miss) - console_cycles(&w, hit);
        assert!(
            console > 18.0 && cellgov < console - MFFS_SHORT_BY,
            "loops {miss} and {hit}: the ERAT miss adds {cellgov:.2} cycles to CellGov's \
             pass and {console:.2} to the console's",
        );
    }
}

#[test]
fn every_loop_but_the_mffs_ones_replays_within_a_tenth_of_the_console() {
    let w = console_words();
    crate::console_ppu_issue_timing::assert_loops_within_band(
        [0, 1, 2, 3, 4, 9, 10, 11, 12, 13],
        0.10,
        cellgov_cycles,
        |k| console_cycles(&w, k),
    );
}

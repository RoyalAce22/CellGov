//! CellGov's PPU timing against the `ppu_issue_derat_cross` console
//! capture. Each loop loads an L1-held line H, runs plain loads and a
//! load X across a 4 KB block boundary, loads H again and runs a multiply
//! chain. The loops differ in which blocks of X the data ERAT holds:
//!
//! - loop 1: three plain loads, all of them miss the ERAT;
//! - loop 2: three plain loads, all of them hit;
//! - loop 3: X misses its first block, and two plain loads miss;
//! - loop 4: X misses its second block, and two plain loads miss;
//! - loop 5: X and two plain loads hit;
//! - loop 6: X misses both blocks, and four plain loads miss.
//!
//! The tests assert what the ERAT misses of X add, against loop 5, once
//! each test subtracts the misses of the plain loads. On the console, ERAT
//! misses that follow each other closely cost less each, and in CellGov
//! they do not, so two tests name that difference. The documents allow
//! one outstanding D-ERAT miss, so the misses do not overlap.
//! [CBE-Handbook p:319 s:10.7.2.3] the PPE allows one outstanding D-ERAT miss from either thread.

use crate::console_ppu_issue_timing::{replay_beside_for, Replay, Seed, Sibling};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_derat_cross";

/// The loops the capture times.
const LOOPS: usize = 8;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_4358;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `ld r11, 0(r12)`, `add r12, r10, r11`: the L1-held line H.
const P: [u32; 2] = [0xe96c_0000, 0x7d8a_5a14];
/// `add r12, r10, r11`.
const ADD: u32 = 0x7d8a_5a14;
/// `mulld r12, r12, r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;
/// `ld r11, 0(r21)` to `ld r11, 0(r24)`, and `ld r11, 0(r26)`: X.
const T21: u32 = 0xe975_0000;
const T22: u32 = 0xe976_0000;
const T23: u32 = 0xe977_0000;
const T24: u32 = 0xe978_0000;
const X: u32 = 0xe97a_0000;
/// nop; addis r25,r25,1; rlwinm r25,r25,0,13,31
const TN: [u32; 3] = [0x6000_0000, 0x3f39_0001, 0x5739_037e];

/// Each loop's body between its two loads of H.
const BODIES: [&[u32]; LOOPS] = [
    &TN,
    &[T21, ADD, T22, ADD, T23, ADD],
    &[T21, ADD, T22, ADD, T23, ADD],
    &[X, ADD, T21, ADD, T22, ADD],
    &[X, ADD, T21, ADD, T22, ADD],
    &[X, ADD, T21, ADD, T22, ADD],
    &[X, ADD, T21, ADD, T22, ADD, T23, ADD, T24, ADD],
    &TN,
];

/// Where the replay places the probe's buffers. Z is 128 KB aligned.
///
/// A sits 16 KB below a 64 KB boundary, though the probe's A is 64 KB
/// aligned. That keeps H in L1 set 5 and puts H's block in ERAT class 28,
/// where the console's H is in class 0 or 16. The console's loops 3 and 4
/// time alike, so H did not miss the ERAT there, and the replay's H does
/// not miss either.
const A: u64 = 0x81_c000;
const Z: u64 = 0x84_0000;

/// The registers each loop reads: H, the chain, one, X and the Ts.
macro_rules! seeds {
    ($($t:expr),*) => {
        &[
            Seed::Gpr(10, A + 5 * 128),
            Seed::Gpr(12, A + 5 * 128),
            Seed::Gpr(15, 1),
            Seed::Gpr(26, Z + 0xffc),
            $($t,)*
            // Sizes the replay's memory past the buffer Z.
            Seed::Ring(5, Z + 0x6_0000, 128, false),
        ]
    };
}

const SEEDS: [&[Seed]; LOOPS] = [
    seeds!(),
    seeds!(
        Seed::Gpr(21, Z + 0x6200),
        Seed::Gpr(22, Z + 0x2_6200),
        Seed::Gpr(23, Z + 0x4_6200)
    ),
    seeds!(
        Seed::Gpr(21, Z + 0x8400),
        Seed::Gpr(22, Z + 0x9400),
        Seed::Gpr(23, Z + 0xa400)
    ),
    seeds!(Seed::Gpr(21, Z + 0x2_0600), Seed::Gpr(22, Z + 0x4_0600)),
    seeds!(Seed::Gpr(21, Z + 0x2_1800), Seed::Gpr(22, Z + 0x4_1800)),
    seeds!(Seed::Gpr(21, Z + 0xcc00), Seed::Gpr(22, Z + 0xdc00)),
    seeds!(
        Seed::Gpr(21, Z + 0x2_0a00),
        Seed::Gpr(22, Z + 0x4_0a00),
        Seed::Gpr(23, Z + 0x2_1e00),
        Seed::Gpr(24, Z + 0x4_1e00)
    ),
    seeds!(),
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
    assert_eq!(words[2 * LOOPS], 0, "both buffers are aligned");
    words
}

/// Loop `k`'s fastest run, in core cycles per iteration.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// CellGov's cycles per iteration for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let mut words = [&P[..], BODIES[k], &P, &[MULLD; 40]].concat();
    words.push(0x4200_0000 | ((4 * words.len() as u32).wrapping_neg() & 0xfffc));
    let r = Replay {
        loop_index: k,
        words: Box::leak(words.into_boxed_slice()),
        seeds: SEEDS[k],
    };
    replay_beside_for(&r, 0, &ALONE, ITERATIONS).expect("the loop replays")
}

/// What the ERAT misses of X add to loop `miss`'s pass: its cycles less
/// loop 5's, less what its plain loads cost beyond loop 5's two that hit.
/// A plain load that misses costs a third of loop 1 over loop 0, and one
/// that hits a third of loop 2 over loop 0. `plain` is the loop's count of
/// plain loads that miss.
fn crossing_added(cycles: impl Fn(usize) -> f64, miss: usize, plain: f64) -> f64 {
    let missing = (cycles(1) - cycles(0)) / 3.0;
    let holding = (cycles(2) - cycles(0)) / 3.0;
    cycles(miss) - cycles(5) - (plain * missing - 2.0 * holding)
}

/// The console's and CellGov's added cycles for loops 3, 4 and 6: X
/// misses its first block, its second block, and both.
fn added(k: usize) -> (f64, f64) {
    let w = console_words();
    let plain = if k == 6 { 4.0 } else { 2.0 };
    (
        crossing_added(|i| console_cycles(&w, i), k, plain),
        crossing_added(cellgov_cycles, k, plain),
    )
}

/// The most cycles by which what an ERAT miss adds to CellGov's pass may
/// differ from what it adds to the console's.
const ADDED_GAP: f64 = 4.0;

#[test]
fn a_block_of_a_crossing_load_costs_the_console_and_cellgov_the_same_first_or_second() {
    let first = added(3);
    let second = added(4);
    for (who, first, second) in [
        ("the console", first.0, second.0),
        ("CellGov", first.1, second.1),
    ] {
        assert!(
            (first - second).abs() <= 2.0,
            "{who} adds {first:.2} cycles for a miss of the first block and \
             {second:.2} for the second"
        );
    }
}

#[test]
fn a_crossing_load_that_misses_both_blocks_costs_the_console_and_cellgov_twice_one_block() {
    let first = added(3);
    let both = added(6);
    for (who, first, both) in [
        ("the console", first.0, both.0),
        ("CellGov", first.1, both.1),
    ] {
        let ratio = both / first;
        assert!(
            (1.8..=2.2).contains(&ratio),
            "{who} adds {both:.2} cycles for two blocks and {first:.2} for one"
        );
    }
}

/// On the console, ERAT misses that follow each other closely cost less
/// each, and CellGov charges each in full.
#[test]
fn cellgov_charges_each_of_three_close_plain_erat_misses_in_full() {
    let w = console_words();
    let one = |cycles: &dyn Fn(usize) -> f64| (cycles(1) - cycles(2)) / 3.0;
    let console = one(&|k| console_cycles(&w, k));
    let cellgov = one(&cellgov_cycles);
    assert!(
        cellgov - console > ADDED_GAP && cellgov - console < 3.0 * ADDED_GAP,
        "a plain load that misses adds {cellgov:.2} cycles to CellGov's pass and \
         {console:.2} to the console's, among two others"
    );
}

/// The same difference for the blocks of a crossing load: CellGov charges
/// the isolated cost of a block that `ppu_issue_derat_memory` captures,
/// and the console charges less among other misses.
#[test]
fn cellgov_charges_each_block_of_a_close_crossing_load_in_full() {
    for k in [3, 4, 6] {
        let (console, cellgov) = added(k);
        assert!(
            cellgov - console > ADDED_GAP && cellgov - console < 10.0 * ADDED_GAP,
            "loop {k}: the ERAT misses of the crossing load add {cellgov:.2} cycles to \
             CellGov's pass and {console:.2} to the console's, among other misses"
        );
    }
}

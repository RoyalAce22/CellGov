//! CellGov's PPU timing against the `ppu_issue_touch_page` console capture.
//!
//! The loads in loops 4 and 5 have a separate ERAT miss comparison in
//! `console_ppu_issue_derat_access`.

use crate::console_ppu_issue_timing::{replay_beside_for, Replay, Seed, Sibling};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_touch_page";

const LOOPS: usize = 7;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_5450;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `ld r11, 0(r12)`, `add r12, r10, r11`: the L1-held line H.
const P: [u32; 2] = [0xe96c_0000, 0x7d8a_5a14];
/// `nop`, `addis r25, r25, 1`, `clrlwi r25, r25, 9`.
const TN: [u32; 3] = [0x6000_0000, 0x3f39_0001, 0x5739_027e];
/// [`TN`] with `dcbt r24, r25` for the `nop`: a line in H's set.
const TS: [u32; 3] = [0x7c18_ca2c, 0x3f39_0001, 0x5739_027e];
/// [`TN`] with `dcbt r23, r25` for the `nop`: a line in L1 set 21.
const TQ: [u32; 3] = [0x7c17_ca2c, 0x3f39_0001, 0x5739_027e];
/// `dcbt r28, r27`, `addi r27, r27, 256`, `rlwinm r27, r27, 0, 10, 31`.
const TO: [u32; 3] = [0x7c1c_da2c, 0x3b7b_0100, 0x577b_02be];
/// `mulld r12, r12, r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;

/// Where the replay places the probe's buffers.
const A: u64 = 0x80_0000;
const S: u64 = 0x100_0000;
const O: u64 = 0x200_0000;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, A + 5 * 128),
    Seed::Gpr(12, A + 5 * 128),
    Seed::Gpr(15, 1),
    Seed::Gpr(23, S + 0x8000 + 21 * 128),
    Seed::Gpr(24, S + 0x8000 + 37 * 128),
    Seed::Gpr(25, 0),
    Seed::Gpr(27, 0),
    Seed::Gpr(28, O),
    // Sizes the replay's memory past the buffer of O lines.
    Seed::Ring(30, O, 0x41_0000, false),
];

/// No sibling: the loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// Each replay times 64 passes after warm-up. Loop 3 uses 16 touched lines per 4 KB block.
const ITERATIONS: u64 = 64;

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
    assert_eq!(words[2 * LOOPS], 0, "every buffer is 64 KB aligned");
    words
}

/// Loop `k`'s fastest run, in core cycles an iteration.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// CellGov's cycles an iteration for the loop that does `x` between its
/// two loads of H.
fn cellgov_cycles(k: usize, x: &[u32; 3]) -> f64 {
    let mut words = [&P[..], x, &P, &[MULLD; 40]].concat();
    words.push(0x4200_0000 | ((4 * words.len() as u32).wrapping_neg() & 0xfffc));
    let r = Replay {
        loop_index: k,
        words: Box::leak(words.into_boxed_slice()),
        seeds: SEEDS,
    };
    replay_beside_for(&r, 0, &ALONE, ITERATIONS).expect("the loop replays")
}

/// Maximum error in the touch cost, in core cycles per iteration.
const ADDED_GAP: f64 = 4.0;

#[test]
fn a_memory_touch_adds_its_erat_miss_in_a_new_4_kb_block_in_any_l1_set() {
    let w = console_words();
    let (cellgov_none, console_none) = (cellgov_cycles(0, &TN), console_cycles(&w, 0));
    for (k, x) in [(1, &TS), (2, &TQ), (3, &TO)] {
        let cellgov = cellgov_cycles(k, x) - cellgov_none;
        let console = console_cycles(&w, k) - console_none;
        assert!(
            (cellgov - console).abs() <= ADDED_GAP,
            "loop {k}: the touch adds {cellgov:.2} cycles to CellGov's pass and \
             {console:.2} to the console's, more than {ADDED_GAP} apart",
        );
    }
}

//! Checks the `ppu_issue_touch_forms` console capture for touches with a
//! TH field, paired touches, L2 hits and modified-line flushes.
//!
//! Loop 10 is outside the checks. CellGov lacks the extra wait for an
//! earlier store's modified line. The loop takes 14 cycles per load on
//! the console and 6 in CellGov.

use crate::console_ppu_issue_timing::{replay, Replay, Seed};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_touch_forms";

/// The payload's word 25 when the probe wrote every word.
const DONE: u64 = 0x5050_544f;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// The loads in each loop's body.
const LOADS: f64 = 4.0;

fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 208);
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words[25], DONE, "the probe wrote every word");
    assert_eq!((words[23], words[24]), (5, u64::from(ITERATIONS_LOG2)));
    words
}

/// Fastest console run in core cycles per load.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64 / LOADS
}

fn looped(body: &[u32]) -> &'static [u32] {
    let mut words = body.to_vec();
    words.push(0x4200_0000 | ((4 * body.len() as u32).wrapping_neg() & 0xfffc));
    Box::leak(words.into_boxed_slice())
}

const LD: u32 = 0xe884_0000;
/// `addi r10, r4, 1024`: the line eight ahead.
const AHEAD: u32 = 0x3944_0400;
/// `addis r11, r4, 64`: the line 4 MB ahead.
const FAR: u32 = 0x3d64_0040;
const DCBT: u32 = 0x7c00_522c;
const DCBT_FAR: u32 = 0x7c00_5a2c;
/// `dcbt 0, r10, 8`: TH = '1000', a data-stream setup form.
const DCBT_TH8: u32 = 0x7d00_522c;
/// `dcbt 0, r10, 10`: TH = '1010', a data-stream control form.
const DCBT_TH10: u32 = 0x7d40_522c;
const DCBTST_TH10: u32 = 0x7d40_51ec;
/// `dcbt 0, r10, 1`: TH = '0001'.
const DCBT_TH1: u32 = 0x7c20_522c;
/// `std r4, 8(r4)`: modifies the line the next load reads.
const STD: u32 = 0xf884_0008;
const DCBST: u32 = 0x7c00_206c;
const DCBF: u32 = 0x7c00_20ac;

const MEM_RING: u64 = 0x100_0000;
const L2_RING: u64 = 0x40_0000;
const L1_RING: u64 = 0x80_0000;

const MEM_SEED: &[Seed] = &[Seed::Ring(4, MEM_RING, 8 * 1024 * 1024, false)];
const L2_SEED: &[Seed] = &[Seed::Ring(4, L2_RING, 256 * 1024, false)];
const L1_SEED: &[Seed] = &[Seed::Ring(4, L1_RING, 16 * 1024, false)];

/// Loop bodies and rings in console payload order.
fn loops() -> [(Vec<u32>, &'static [Seed]); 11] {
    let rep = |words: &[u32]| words.repeat(4);
    [
        (rep(&[AHEAD, DCBT_TH8, LD]), MEM_SEED),
        (rep(&[AHEAD, DCBT_TH10, LD]), MEM_SEED),
        (rep(&[AHEAD, DCBTST_TH10, LD]), MEM_SEED),
        (rep(&[AHEAD, DCBT_TH1, LD]), MEM_SEED),
        (rep(&[AHEAD, DCBT, FAR, DCBT_FAR, LD]), MEM_SEED),
        (rep(&[AHEAD, LD]), MEM_SEED),
        (rep(&[AHEAD, DCBT, LD]), L2_SEED),
        (rep(&[AHEAD, LD]), L2_SEED),
        (rep(&[STD, DCBST, LD]), L1_SEED),
        (rep(&[STD, DCBF, LD]), L1_SEED),
        (rep(&[STD, LD]), L1_SEED),
    ]
}

fn cellgov_cycles(k: usize, body: Vec<u32>, seeds: &'static [Seed]) -> f64 {
    let r = Replay {
        loop_index: k,
        words: looped(&body),
        seeds,
    };
    replay(&r, 0).expect("the loop replays") / LOADS
}

/// Each loop's cycles a load: (CellGov, the console's fastest run).
fn rows() -> Vec<(f64, f64)> {
    let w = console_words();
    loops()
        .into_iter()
        .enumerate()
        .map(|(k, (body, seeds))| (cellgov_cycles(k, body, seeds), console_cycles(&w, k)))
        .collect()
}

/// Relative tolerance based on the fastest console run.
const GAP: f64 = 0.02;

/// Relative gap for a chase in line order without effective touches.
/// The model uses other chases for its load latencies. The console's
/// line-order chase is up to 10% faster through memory.
const IN_ORDER_CHASE_GAP: f64 = 0.10;

const TOUCHED: [usize; 6] = [2, 3, 4, 6, 8, 9];

/// The loops that touch no line: TH = '1000', TH = '1010', and the chase
/// alone through each ring.
const UNTOUCHED: [usize; 4] = [0, 1, 5, 7];

fn assert_within(rows: &[(f64, f64)], k: usize, gap: f64) {
    let (cellgov, console) = rows[k];
    assert!(
        (console - cellgov).abs() / console <= gap,
        "loop {k}: CellGov {cellgov:.2} cycles a load, the console's fastest {console:.2}, \
         more than {gap} of it apart: {rows:?}",
    );
}

#[test]
fn each_touch_form_and_modified_line_flush_times_within_two_percent_of_the_console() {
    let rows = rows();
    for k in TOUCHED {
        assert_within(&rows, k, GAP);
    }
}

#[test]
fn a_dcbt_stream_form_touches_no_line_and_times_as_the_chase_alone() {
    let rows = rows();
    for k in UNTOUCHED {
        assert_within(&rows, k, IN_ORDER_CHASE_GAP);
    }
    for k in [0, 1] {
        // A touch would fetch each line ahead of its load.
        for (who, cycles, alone) in [
            ("CellGov", rows[k].0, rows[5].0),
            ("console", rows[k].1, rows[5].1),
        ] {
            assert!(
                cycles >= alone,
                "loop {k}: {who} {cycles:.2} cycles a load, faster than the chase alone {alone:.2}",
            );
        }
    }
}

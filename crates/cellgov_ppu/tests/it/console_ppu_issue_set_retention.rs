//! CellGov's PPU timing against the `ppu_issue_set_retention` console
//! capture. Each loop runs a chain of loads of lines B0 to B7 of one L1
//! set, where each load's address waits for the load before it:
//!
//! - loops 0 to 5: the chain cycles 1, 4, 3, 5, 6 or 8 lines through the
//!   set;
//! - loop 6: loop 1 in another set;
//! - loops 9 and 10: B0 to B3, B0 again, B4, then B1 to B3 in order or
//!   in reverse, which a true LRU and a tree pseudo-LRU replace apart;
//! - loop 11: B0 to B3, a load of B4 off the chain, then B0 to B3;
//! - loops 7 and 8: B0 to B3 in set 37 or set 10, 56 dependent `mulld`,
//!   then B0;
//! - loop 17: B0 to B3, then a nop.
//!
//! Loops 0, 1, 2, 6, 7, 8 and 17 hit the L1 at each load, and a test
//! asserts their cycles. CellGov's chain takes 7 cycles a link that hits
//! the L1, as the console's does. It takes 48 a link that misses to the
//! L2, and the console takes 70. So another test compares the misses a
//! pass, which each side gives in its own cycles.
//!
//! The tests do not assert loops 12 to 16 and 18 to 21. They time the
//! chain after a touch or loads off the chain, and those cycles depend
//! on the cycles of a link that misses.

use crate::console_ppu_issue_timing::{replay, Replay, Seed};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_set_retention";

/// The loops the capture times.
const LOOPS: usize = 22;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_5352;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `add r12, r10, r11`: keeps the chain at B4 of set 37.
const ADD_37: u32 = 0x7d8a_5a14;
/// `add r12, r16, r11`: keeps the chain at B4 of set 10.
const ADD_10: u32 = 0x7d90_5a14;
/// `ld r11, 0(r12)`.
const LD_R11: u32 = 0xe96c_0000;
/// `ld r9, 0(r10)`: B4, off the chain.
const LD_B4_OFF_CHAIN: u32 = 0xe92a_0000;
/// `mulld r12, r12, r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;
/// `ori 0, 0, 0`.
const NOP: u32 = 0x6000_0000;

/// Where the replay places the 64 KB conflict buffer.
const CONFLICT: u64 = 0x80_0000;
/// B4 of set 37 and of set 10.
const B4_37: u64 = CONFLICT + 32 * 1024 + 37 * 128;
const B4_10: u64 = CONFLICT + 32 * 1024 + 10 * 128;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, B4_37),
    Seed::Gpr(12, B4_37),
    Seed::Gpr(15, 1),
    Seed::Gpr(16, B4_10),
    // Sizes the replay's memory past the conflict buffer.
    Seed::Ring(30, 0x100_0000, 0x10_0000, false),
];

/// [`SEEDS`] with the chain in set 10.
const SEEDS_10: &[Seed] = &[
    Seed::Gpr(10, B4_37),
    Seed::Gpr(12, B4_10),
    Seed::Gpr(15, 1),
    Seed::Gpr(16, B4_10),
    Seed::Ring(30, 0x100_0000, 0x10_0000, false),
];

/// Whether loop `k`'s chain runs in set 10.
fn in_set_10(k: usize) -> bool {
    k == 6 || k == 8
}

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
        (5, u64::from(ITERATIONS_LOG2))
    );
    assert_eq!(words[2 * LOOPS], 0, "the buffer is 64 KB aligned");
    words
}

/// Loop `k`'s fastest run, in core cycles a pass.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// `body` closed by its `bdnz`.
fn looped(body: &[u32]) -> &'static [u32] {
    let mut words = body.to_vec();
    words.push(0x4200_0000 | ((4 * body.len() as u32).wrapping_neg() & 0xfffc));
    Box::leak(words.into_boxed_slice())
}

/// The displacement of line `i` from B4.
fn displacement(i: u32) -> u32 {
    (8192 * i).wrapping_sub(32 * 1024) & 0xffff
}

/// The chain's loads of lines `ls`, each closed by `add`.
fn chain(ls: &[u32], add: u32) -> Vec<u32> {
    ls.iter()
        .flat_map(|&i| [LD_R11 | displacement(i), add])
        .collect()
}

/// The chain lines of loop `k`.
fn lines(k: usize) -> &'static [u32] {
    match k {
        0 => &[0; 8],
        1 | 6 | 11 => &[0, 1, 2, 3, 0, 1, 2, 3],
        2 => &[0, 1, 2, 0, 1, 2, 0, 1],
        3 => &[0, 1, 2, 3, 4, 0, 0, 0],
        4 => &[0, 1, 2, 3, 4, 5, 0, 0],
        5 => &[0, 1, 2, 3, 4, 5, 6, 7],
        7 | 8 => &[0, 1, 2, 3, 0],
        9 => &[0, 1, 2, 3, 0, 4, 1, 2, 3],
        10 => &[0, 1, 2, 3, 0, 4, 3, 2, 1],
        17 => &[0, 1, 2, 3],
        _ => panic!("loop {k} is not replayed"),
    }
}

/// Loop `k`'s body, in the probe's order: the chain's first four links,
/// what loop `k` runs after them, the rest of the chain, then a nop for
/// loop 17.
fn body(k: usize) -> Vec<u32> {
    let add = if in_set_10(k) { ADD_10 } else { ADD_37 };
    let (first, last) = lines(k).split_at(4);
    let between = match k {
        7 | 8 => vec![MULLD; 56],
        11 => vec![LD_B4_OFF_CHAIN],
        _ => Vec::new(),
    };
    let tail = if k == 17 { vec![NOP] } else { Vec::new() };
    [chain(first, add), between, chain(last, add), tail].concat()
}

/// CellGov's cycles a pass for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let r = Replay {
        loop_index: k,
        words: looped(&body(k)),
        seeds: if in_set_10(k) { SEEDS_10 } else { SEEDS },
    };
    replay(&r, 0).expect("the loop replays")
}

/// The loops whose loads each hit the L1.
const HITS: [usize; 7] = [0, 1, 2, 6, 7, 8, 17];

/// The most cycles a pass by which CellGov's loop of L1 hits may lie
/// from the console's fastest run. The model counts whole cycles, and
/// loop 7's fastest run is 819.5 cycles.
const HIT_GAP: f64 = 1.0;

#[test]
fn a_chain_of_l1_hits_through_one_set_takes_the_console_s_cycles() {
    let w = console_words();
    for k in HITS {
        let (ours, theirs) = (cellgov_cycles(k), console_cycles(&w, k));
        assert!(
            (ours - theirs).abs() <= HIT_GAP,
            "loop {k}: CellGov {ours:.2} cycles a pass, the console's fastest {theirs:.2}",
        );
    }
}

/// The loop whose chain loads one line: every link hits.
const ONE_LINE: usize = 0;
/// The loop whose chain loads 8 lines: every link misses.
const EIGHT_LINES: usize = 5;
/// The links of the chains of loops 0 and 5.
const EIGHT_LINKS: f64 = 8.0;

/// The misses a pass of a loop whose chain has `links` links and takes
/// `cycles`. `one` and `eight` are the same side's cycles of loops 0
/// and 5.
fn misses(cycles: f64, links: usize, (one, eight): (f64, f64)) -> f64 {
    let hit = one / EIGHT_LINKS;
    let miss = eight / EIGHT_LINKS - hit;
    (cycles - links as f64 * hit) / miss
}

/// The loops whose misses a pass the test compares.
const COMPARED: [usize; 8] = [1, 2, 3, 4, 6, 9, 10, 11];

/// The most misses a pass by which CellGov and the console may differ.
const MISS_GAP: f64 = 0.5;

#[test]
fn a_chain_of_loads_through_one_l1_set_misses_as_often_as_on_the_console() {
    let w = console_words();
    let ours_base = (cellgov_cycles(ONE_LINE), cellgov_cycles(EIGHT_LINES));
    let theirs_base = (
        console_cycles(&w, ONE_LINE),
        console_cycles(&w, EIGHT_LINES),
    );
    for k in COMPARED {
        let links = lines(k).len();
        let ours = misses(cellgov_cycles(k), links, ours_base);
        let theirs = misses(console_cycles(&w, k), links, theirs_base);
        assert!(
            (ours - theirs).abs() <= MISS_GAP,
            "loop {k}: CellGov misses {ours:.2} times a pass, the console {theirs:.2}",
        );
    }
}

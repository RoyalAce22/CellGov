//! CellGov's PPU timing of a caching-inhibited load after touches of
//! memory lines, against the `ppu_issue_touch_inhibited_wait` and
//! `ppu_issue_touch_inhibited_count` console captures.
//!
//! Each loop loads an L1-held line H, sends touches of memory lines in
//! other sets or `nop` in their place, loads again, and runs a multiply
//! chain. The load that follows the touches is of RSX local memory, which
//! is caching-inhibited, in every loop but two of the first capture.
//!
//! `ppu_issue_touch_inhibited_wait`:
//! - loops 0 and 1: 8 `nop` or 8 touches, then a load of local memory;
//! - loops 2 and 3: the same, then a load of H;
//! - loops 4 and 5: loops 0 and 1 again.
//!
//! `ppu_issue_touch_inhibited_count`:
//! - loops 0 to 5: 1, 2 or 4 `nop` or touches, then a load of local
//!   memory;
//! - loops 6 and 7: 8 `nop` or 8 touches and 200 independent `addi`, then
//!   a load of local memory.

use crate::console_ppu_issue_timing::{replay_beside_for, Replay, Seed, Sibling};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The local memory address that libgcm gives a game process.
const LOCAL: u64 = 0xC000_0000;

/// The word of local memory that the loops load, past [`LOCAL`].
const SITE: u64 = 0x10_3000;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `ld r11, 4096(r12)`, `add r12, r10, r11`: the L1-held line H.
const P: [u32; 2] = [0xe96c_1000, 0x7d8a_5a14];
/// `lwz r16, 0(r21)`, `and r11, r16, r22`, `add r12, r10, r11`: the word
/// of local memory, which feeds the chain.
const ILD: [u32; 3] = [0x8215_0000, 0x7e0b_b038, 0x7d8a_5a14];
/// `dcbt r28, r27`.
const DCBT_O: u32 = 0x7c1c_da2c;
/// `addi r27, r27, 256`.
const NEXT_O: u32 = 0x3b7b_0100;
/// `rlwinm r27, r27, 0, 10, 31`.
const WRAP_O: u32 = 0x577b_02be;
/// `addi r9, r8, 1`.
const INDEPENDENT: u32 = 0x3928_0001;
/// `mulld r12, r12, r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;
/// `ori 0, 0, 0`.
const NOP: u32 = 0x6000_0000;

/// Where the replay places the probe's two buffers.
const A: u64 = 0x80_0000;
const O: u64 = 0x100_0000;

const SEEDS: &[Seed] = &[
    Seed::Gpr(8, 0),
    Seed::Gpr(10, A + 640),
    Seed::Gpr(12, A + 640),
    Seed::Gpr(15, 1),
    Seed::Gpr(21, LOCAL + SITE),
    Seed::Gpr(22, 0),
    Seed::Gpr(27, 0),
    Seed::Gpr(28, O),
    // Sizes the replay's memory past the buffer of touched lines.
    Seed::Ring(30, O, 0x41_0000, false),
    Seed::Inhibited(LOCAL, 0x20_0000),
];

/// The console's payload as big-endian words.
fn console_words(probe: &str, loops: usize, done: u64) -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(probe, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * loops + 6), "{probe}");
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(
        &words[2 * loops..],
        [0, LOCAL, 0, 5, u64::from(ITERATIONS_LOG2), done],
        "{probe}: rsxInit, local memory, alignment, runs, iterations and the done word"
    );
    words
}

/// Loop `k`'s fastest run, in core cycles an iteration.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// `body` closed by its `bdnz`.
fn looped(body: &[u32]) -> &'static [u32] {
    let mut words = body.to_vec();
    words.push(0x4200_0000 | ((4 * body.len() as u32).wrapping_neg() & 0xfffc));
    Box::leak(words.into_boxed_slice())
}

/// `n` touches, or `n` `nop` in their place, and the wrap of their ring.
fn touches(n: usize, touch: bool) -> Vec<u32> {
    (0..n)
        .flat_map(|_| [if touch { DCBT_O } else { NOP }, NEXT_O])
        .chain([WRAP_O])
        .collect()
}

/// No sibling: the loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// The iterations that each replay times, after as many iterations that
/// warm it. Each pass reaches its steady state within a few iterations.
const ITERATIONS: u64 = 32;

/// CellGov's cycles an iteration for the loop `body`.
fn cellgov_cycles(index: usize, body: &[u32]) -> f64 {
    let r = Replay {
        loop_index: index,
        words: looped(body),
        seeds: SEEDS,
    };
    replay_beside_for(&r, 0, &ALONE, ITERATIONS).expect("the loop replays")
}

/// A loop of the first capture: 8 touches or `nop`, then a load of local
/// memory, or in loops 2 and 3 none, before the load of H.
fn wait_body(k: usize) -> Vec<u32> {
    let touch = k % 2 == 1;
    let after: &[u32] = if matches!(k, 2 | 3) { &[] } else { &ILD };
    [&P[..], &touches(8, touch), after, &P, &[MULLD; 80]].concat()
}

/// A loop of the second capture.
fn count_body(k: usize) -> Vec<u32> {
    let touch = k % 2 == 1;
    let (n, delay) = [(1, 0), (2, 0), (4, 0), (8, 200)][k / 2];
    [
        &P[..],
        &touches(n, touch),
        &vec![INDEPENDENT; delay],
        &ILD,
        &P,
        &[MULLD; 80],
    ]
    .concat()
}

/// One case: its name, the capture's name, loop count and done word, the
/// loop with `nop`, the loop with touches, and CellGov's extra less the
/// console's, in cycles an iteration.
type Row<'a> = (&'a str, &'a str, usize, u64, usize, usize, f64);

/// The most cycles an iteration by which CellGov's extra less the
/// console's may lie from its row's value.
const SLACK: f64 = 3.0;

/// The cycles an iteration that the touches add to the loop, in CellGov
/// and on the console.
fn extras(probe: &str, loops: usize, done: u64, nop: usize, touch: usize) -> (f64, f64) {
    let w = console_words(probe, loops, done);
    let body = |k: usize| {
        if probe == "ppu_issue_touch_inhibited_wait" {
            wait_body(k)
        } else {
            count_body(k)
        }
    };
    let cellgov = cellgov_cycles(touch, &body(touch)) - cellgov_cycles(nop, &body(nop));
    let console = console_cycles(&w, touch) - console_cycles(&w, nop);
    (cellgov, console)
}

const WAIT: &str = "ppu_issue_touch_inhibited_wait";
const COUNT: &str = "ppu_issue_touch_inhibited_count";
const WAIT_DONE: u64 = 0x5050_4957;
const COUNT_DONE: u64 = 0x5050_4943;

/// The rows of a load of local memory. Rows are sorted by name.
///
/// The console's load costs 498, 489, 523 and 940 cycles more after 1, 2,
/// 4 and 8 touches. CellGov's load waits for the last line to arrive.
/// CellGov spaces the requests of the touches by their interval to
/// memory. With 4 touches CellGov is far over. The console's four lines
/// arrive about together, and its second four follow the first.
const ROWS: [Row; 6] = [
    ("1 touch", COUNT, 8, COUNT_DONE, 0, 1, -56.0),
    ("2 touches", COUNT, 8, COUNT_DONE, 2, 3, 23.0),
    ("4 touches", COUNT, 8, COUNT_DONE, 4, 5, 129.0),
    ("8 touches", WAIT, 6, WAIT_DONE, 0, 1, -8.0),
    ("8 touches and 200 addi", COUNT, 8, COUNT_DONE, 6, 7, 5.0),
    ("8 touches, repeated", WAIT, 6, WAIT_DONE, 4, 5, 3.0),
];

/// The rows of a load of the L1-held line H after the touches. The
/// console's touches add 44 cycles, and CellGov's 62.
const CACHEABLE_ROWS: [Row; 1] = [("8 touches", WAIT, 6, WAIT_DONE, 2, 3, 18.0)];

/// The rows of `rows` whose CellGov extra less the console's lies more
/// than [`SLACK`] from the row's value, one message each.
fn misses(rows: &[Row]) -> Vec<String> {
    let mut misses = Vec::new();
    for &(name, probe, loops, done, nop, touch, residual) in rows {
        let (cellgov, console) = extras(probe, loops, done, nop, touch);
        let off = cellgov - console - residual;
        if off.is_nan() || off.abs() > SLACK {
            misses.push(format!(
                "{name}: touches add {console:.1} cycles to the console's pass and \
                 {cellgov:.1} to CellGov's, {off:.1} from the residual {residual}",
            ));
        }
    }
    misses
}

#[test]
fn a_load_of_local_memory_waits_for_the_lines_that_touches_bring() {
    let misses = misses(&ROWS);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn a_load_of_a_cacheable_line_waits_only_for_the_last_touch_to_take_its_request() {
    let misses = misses(&CACHEABLE_ROWS);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

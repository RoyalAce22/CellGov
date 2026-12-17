//! CellGov's PPU timing against the `ppu_issue_victim_layout` console
//! capture. Each loop loads four lines L0 to L3 of one L1 set in order,
//! so L0 becomes the set's next victim, and then does one of these:
//!
//! - body 0: no touch, then a multiply chain and a load of L0;
//! - body 1: a touch of a memory line of the set, the multiply chain,
//!   then a load of L0 after the touch reload returns;
//! - body 2: body 1 with a hit on L0 before the reload returns;
//! - body 3: body 1 with no load of L0.
//!
//! Four layouts place L0 to L3 in two buffers and two runs of L2 sets,
//! and the capture runs each loop in two rounds. The console takes the
//! same cycles in every layout and round, to 1 cycle, and a hit on L0
//! before the reload returns adds none. The `ppu_issue_reload_return`
//! capture times bodies 1 and 2 as its loops 7 and 8 up to 156 cycles
//! slower.

use crate::console_ppu_issue_timing::{replay_beside_for, Replay, Seed, Sibling};
use crate::console_ppu_issue_touch_reload::{assert_within, IN_ORDER_CHASE_GAP};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_victim_layout";

/// The loops the capture times: 4 bodies in 4 layouts, in 2 rounds.
const LOOPS: usize = 32;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_564c;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `ld r11, k(r12)`: L0 to L3, 8 KB apart in one L1 set.
const LD_L: [u32; 4] = [0xe96c_0000, 0xe96c_2000, 0xe96c_4000, 0xe96c_6000];
/// `add r12, r10, r11`: L0 again, after the load returns.
const ADD_L0: u32 = 0x7d8a_5a14;
/// `dcbt r24, r25`: a memory line of the set.
const DCBT_B4: u32 = 0x7c18_ca2c;
/// `addis r25, r25, 1`.
const NEXT_B4: u32 = 0x3f39_0001;
/// `clrlwi r25, r25, 9`.
const WRAP_B4: u32 = 0x5739_027e;
/// `mulld r12, r12, r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;
/// `ori 0, 0, 0`.
const NOP: u32 = 0x6000_0000;

/// Where the replay places the probe's three buffers.
const CONFLICT: u64 = 0x80_0000;
const R_BUF: u64 = 0x90_0000;
const FAR: u64 = 0x100_0000;
/// The offset of the L1 set, 37, in a line address.
const SET_OFF: u64 = 37 * 128;

/// L0's address in each layout.
const L0: [u64; 4] = [
    CONFLICT + 0x8000 + SET_OFF,
    CONFLICT + SET_OFF,
    R_BUF + SET_OFF,
    R_BUF + 0x8000 + SET_OFF,
];

/// The seeds of the layout whose L0 is at `l0`.
const fn seeds(l0: u64) -> [Seed; 6] {
    [
        Seed::Gpr(10, l0),
        Seed::Gpr(12, l0),
        Seed::Gpr(15, 1),
        Seed::Gpr(24, FAR + 0x8000 + SET_OFF),
        Seed::Gpr(25, 0),
        // Sizes the replay's memory past the buffer of B4 lines.
        Seed::Ring(30, FAR + 0x90_0000, 0x10_0000, false),
    ]
}

const SEEDS: [[Seed; 6]; 4] = [seeds(L0[0]), seeds(L0[1]), seeds(L0[2]), seeds(L0[3])];

/// The console's payload as big-endian words.
fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * LOOPS + 4));
    let words: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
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

/// `body` closed by its `bdnz`.
fn looped(body: &[u32]) -> &'static [u32] {
    let mut words = body.to_vec();
    words.push(0x4200_0000 | ((4 * body.len() as u32).wrapping_neg() & 0xfffc));
    Box::leak(words.into_boxed_slice())
}

/// Body `b`, in the probe's order.
fn body(b: usize) -> Vec<u32> {
    let chain: Vec<u32> = LD_L.iter().flat_map(|&ld| [ld, ADD_L0]).collect();
    let touch = [DCBT_B4, NEXT_B4, WRAP_B4];
    let no_touch = [NOP, NEXT_B4, WRAP_B4];
    let load = [LD_L[0], ADD_L0];
    let nops = [NOP, NOP];
    let (first, before, after): (&[u32], &[u32], &[u32]) = match b {
        0 => (&no_touch, &nops, &load),
        1 => (&touch, &nops, &load),
        2 => (&touch, &load, &load),
        3 => (&touch, &nops, &nops),
        _ => panic!("body {b} is not in the capture"),
    };
    [&chain[..], first, before, &[MULLD; 56], after].concat()
}

/// CellGov's cycles an iteration for body `b` in layout `l`.
fn cellgov_cycles(l: usize, b: usize) -> f64 {
    let r = Replay {
        loop_index: 4 * l + b,
        words: looped(&body(b)),
        seeds: &SEEDS[l],
    };
    replay_beside_for(&r, 0, &ALONE, ITERATIONS).expect("the loop replays")
}

/// The touch body that loads L0 only after the reload returns.
const AFTER_RETURN: usize = 1;
/// The touch body that also hits L0 before the reload returns.
const HIT_BEFORE_RETURN: usize = 2;

/// The most cycles by which what the hit adds to CellGov's pass may
/// differ from what it adds to the console's.
const HIT_GAP: f64 = 4.0;

#[test]
fn a_hit_on_the_victim_before_a_touch_reload_returns_replays_within_the_chase_spread_in_every_layout(
) {
    let w = console_words();
    for l in 0..4 {
        let cellgov: Vec<f64> = (0..4).map(|b| cellgov_cycles(l, b)).collect();
        for round in 0..2 {
            let console = |b: usize| console_cycles(&w, 16 * round + 4 * l + b);
            for (b, &c) in cellgov.iter().enumerate() {
                assert_within(16 * round + 4 * l + b, c, console(b), IN_ORDER_CHASE_GAP);
            }
            let cellgov_hit = cellgov[HIT_BEFORE_RETURN] - cellgov[AFTER_RETURN];
            let console_hit = console(HIT_BEFORE_RETURN) - console(AFTER_RETURN);
            assert!(
                (cellgov_hit - console_hit).abs() <= HIT_GAP,
                "layout {l}, round {round}: the hit adds {cellgov_hit:.2} cycles to \
                 CellGov's pass and {console_hit:.2} to the console's",
            );
        }
    }
}

/// No sibling: the loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// Iterations each replay times, after as many that warm it. Each pass
/// repeats the one before after a few passes; 512 iterations take the
/// test past its time budget.
const ITERATIONS: u64 = 64;

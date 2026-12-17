//! CellGov's PPU timing against the `ppu_issue_miss_chain` console
//! capture.
//!
//! - Loops 0 to 9 time the path from a GPR result to the address of a
//!   load or a store, on L1 hits.
//! - Loops 10 to 25 time chains of loads that miss the L1 and hit the L2:
//!   in one L1 set (S), in eight sets (D) and in two sets (T), with nops
//!   between a load and the `add` that forms the next address.
//!
//! An `addi`, an update form or a load reaches a dependent load's or
//! store's address 3 cycles after it reaches a dependent fixed-point
//! operation (loops 0, 2 and 4 to 8). A chain of L2 hits through `add`
//! takes 46 cycles a link across L1 sets (loops 20, 21 and 24), and 66 to
//! 70 in one set (loops 10 to 14).

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_warmed_for, tick_per, Replay, Seed, SpreadRow,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CACHE_LINE_BYTES, PPU_CYCLES_PER_TB_TICK};

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_miss_chain";

/// The loops the capture times.
const LOOPS: usize = 26;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_4d43;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `addi r12, r12, 0`.
const ADDI: u32 = 0x398c_0000;
/// `ld r11, 0(r12)`.
const LD_H: u32 = 0xe96c_0000;
/// `ld r11, 0(r16)`.
const LD_S: u32 = 0xe970_0000;
/// `std r14, 64(r12)`.
const STD_H: u32 = 0xf9cc_0040;
/// `std r14, 64(r16)`.
const STD_S: u32 = 0xf9d0_0040;
/// `ldu r11, 0(r12)`.
const LDU: u32 = 0xe96c_0001;
/// `stdu r14, 0(r12)`.
const STDU: u32 = 0xf9cc_0001;
/// `stdx r14, r16, r11`.
const STDX: u32 = 0x7dd0_592a;
/// `ldx r9, r16, r11`.
const LDX: u32 = 0x7d30_582a;
/// `add r12, r10, r11`.
const ADD_H: u32 = 0x7d8a_5a14;
/// `ld r12, 8(r12)`: the next line of a ring, as the address.
const P: u32 = 0xe98c_0008;
/// `ld r11, 8(r12)`.
const LD_NEXT: u32 = 0xe96c_0008;
/// `add r12, r11, r14`: the next line of a ring, through the `add`.
const ADD_NEXT: u32 = 0x7d8b_7214;
/// `ori 0, 0, 0`.
const NOP: u32 = 0x6000_0000;

/// Where the replay places the probe's 64 KB buffer.
const BUF: u64 = 0x80_0000;
/// The bytes from one line of an L1 set to the next line of that set.
const WAY: u64 = 8192;

/// The line of L1 set `set`, `way` ways on.
const fn line_at(set: u64, way: u64) -> u64 {
    BUF + set * PPU_CACHE_LINE_BYTES + way * WAY
}

/// A ring of `N` lines: line `k` is in L1 set `set0 + k mod sets`, and
/// `k / sets` ways on.
const fn ring<const N: usize>(set0: u64, sets: u64) -> [u64; N] {
    let mut lines = [0; N];
    let mut k = 0;
    while k < N {
        lines[k] = line_at(set0 + k as u64 % sets, k as u64 / sets);
        k += 1;
    }
    lines
}

const S_RING: [u64; 8] = ring(37, 1);
const D_RING: [u64; 64] = ring(40, 8);
const T_RING: [u64; 16] = ring(50, 2);

/// H and S, the two L1-held lines of loops 0 to 9.
const H: u64 = line_at(60, 0);
const S: u64 = line_at(61, 0);

/// Sizes the replay's memory past the buffer.
const SIZE: Seed = Seed::Ring(30, BUF + 0x1_0000, PPU_CACHE_LINE_BYTES, false);

const SEEDS_H: &[Seed] = &[
    Seed::Gpr(10, H),
    Seed::Gpr(12, H),
    Seed::Gpr(14, 0),
    Seed::Gpr(16, S),
    SIZE,
];
const SEEDS_S: &[Seed] = &[Seed::Gpr(14, 0), Seed::Links(12, &S_RING), SIZE];
const SEEDS_D: &[Seed] = &[Seed::Gpr(14, 0), Seed::Links(12, &D_RING), SIZE];
const SEEDS_T: &[Seed] = &[Seed::Gpr(14, 0), Seed::Links(12, &T_RING), SIZE];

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
        (5, u64::from(ITERATIONS_LOG2))
    );
    assert_eq!(words[2 * LOOPS], 0, "the buffer is 64 KB aligned");
    words
}

/// `ticks` of the time base over a loop's iterations, in core cycles a
/// pass.
fn per_pass(ticks: u64) -> f64 {
    (ticks * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// `body` eight times, closed by its `bdnz`.
fn looped(body: &[u32]) -> &'static [u32] {
    let mut words = body.repeat(8);
    words.push(0x4200_0000 | ((4 * words.len() as u32).wrapping_neg() & 0xfffc));
    Box::leak(words.into_boxed_slice())
}

/// `ld r11, 8(r12)`, `n` nops, then `add r12, r11, r14`.
fn pa(n: usize) -> Vec<u32> {
    [&[LD_NEXT][..], &vec![NOP; n], &[ADD_NEXT]].concat()
}

/// `ld r12, 8(r12)`, then `n` nops.
fn p(n: usize) -> Vec<u32> {
    [&[P][..], &vec![NOP; n]].concat()
}

/// Loop `k`'s link and the registers it starts with.
fn link(k: usize) -> (Vec<u32>, &'static [Seed]) {
    match k {
        0 => (vec![ADDI, LD_H], SEEDS_H),
        1 => (vec![ADDI, LD_S], SEEDS_H),
        2 => (vec![ADDI, STD_H], SEEDS_H),
        3 => (vec![ADDI, STD_S], SEEDS_H),
        4 => (vec![LDU], SEEDS_H),
        5 => (vec![STDU], SEEDS_H),
        6 => (vec![LD_H, STDX], SEEDS_H),
        7 => (vec![LD_H, LDX], SEEDS_H),
        8 => (vec![LD_H, ADD_H], SEEDS_H),
        9 => (vec![ADDI], SEEDS_H),
        10 => (pa(0), SEEDS_S),
        11 => (p(0), SEEDS_S),
        12 => (pa(1), SEEDS_S),
        13 => (pa(2), SEEDS_S),
        14 => (pa(4), SEEDS_S),
        15 => (pa(8), SEEDS_S),
        16 => (pa(16), SEEDS_S),
        17 => (p(4), SEEDS_S),
        18 => (p(16), SEEDS_S),
        19 => (p(0), SEEDS_D),
        20 => (pa(0), SEEDS_D),
        21 => (pa(4), SEEDS_D),
        22 => (pa(16), SEEDS_D),
        23 => (p(0), SEEDS_T),
        24 => (pa(0), SEEDS_T),
        25 => (p(4), SEEDS_D),
        _ => panic!("loop {k} is not in the probe"),
    }
}

/// The passes a replay runs before it times any. The 64-line D ring is in
/// the L2 after its first 8 passes.
const WARM: u64 = 16;

/// The passes a replay times.
const TIMED: u64 = 32;

/// CellGov's cycles a pass for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let (body, seeds) = link(k);
    let r = Replay {
        loop_index: k,
        words: looped(&body),
        seeds,
    };
    replay_warmed_for(&r, WARM, TIMED).expect("the loop replays")
}

/// The loops the model times outside the console's window, each with
/// the signed gap from the fastest run it stays inside, in cycles a pass.
/// Each gap is open work:
/// - loop 3: eight independent `std` to an L1 line take the console 3.1
///   cycles each, and the model 2.1;
/// - loops 10 to 18: a chain of L2 hits in one L1 set takes the console
///   66 to 70 cycles a link, and the model 48, the hold of the set by the
///   reload before. With 8 nops between a load and its `add` (loop 15),
///   the console's link takes 48.5;
/// - loop 19: a chain of L2 hits across L1 sets takes the console 40
///   cycles a link, and the model 41;
/// - loops 16, 18 and 22: 16 nops between a load and the instruction that
///   uses its result make the console's link 59.5 to 64.5 cycles in any
///   set. The model's link stays at 46 or 48.
const RESIDUALS: [(usize, f64); 12] = [
    (3, -8.5),
    (10, -180.0),
    (11, -150.0),
    (12, -155.0),
    (13, -155.0),
    (14, -155.0),
    (15, -4.5),
    (16, -135.0),
    (17, -150.0),
    (18, -95.0),
    (19, 8.5),
    (22, -150.0),
];

#[test]
fn an_address_wait_and_a_chain_of_l2_hits_replay_within_the_spread_or_their_named_residual() {
    let w = console_words();
    let tick = tick_per((1u64 << ITERATIONS_LOG2) as f64);
    let rows: Vec<SpreadRow> = (0..LOOPS)
        .map(|k| {
            (
                k,
                cellgov_cycles(k),
                per_pass(w[2 * k]),
                per_pass(w[2 * k + 1] - w[2 * k]),
                tick,
            )
        })
        .collect();
    assert_within_spread_or_residual(&rows, &RESIDUALS);
}

//! CellGov's timing of caching-inhibited accesses and cancelled touches,
//! against the `ppu_issue_derat_inhibited`,
//! `ppu_issue_derat_inhibited_pairs`, `ppu_issue_derat_cancelled_touch`,
//! `ppu_issue_derat_cancelled_mixed`, `ppu_issue_inhibited_store_done`,
//! `ppu_issue_inhibited_store_order`, `ppu_issue_inhibited_store_gap` and
//! `ppu_issue_inhibited_store_pending` console captures.
//!
//! Each loop of the eight probes loads an L1-held line H, makes one or
//! more accesses to RSX local memory, which is caching-inhibited, loads
//! H again and runs a multiply chain. The M loops reach 4 KB blocks that
//! the ERAT does not hold, and the J loops reach blocks that it holds.
//!
//! The tests:
//! - one checks, for each row comparing two loops, the cycles that the
//!   constants charge the first more than the second;
//! - one replays both loops of each row on the issue model;
//! - one replays every loop of the probes with a load of local memory
//!   whole, so the load counts its full trip.

use crate::console_ppu_issue_timing::{replay_beside_for, Replay, Seed, Sibling};
use cellgov_ps3_abi::hw::ppu_issue::{
    PPU_CACHE_OP_DERAT_MISS_CYCLES, PPU_CANCELLED_TOUCH_DERAT_MISS_CYCLES, PPU_CYCLES_PER_TB_TICK,
    PPU_DERAT_MISS_CYCLES, PPU_STORE_DRAIN_CYCLES,
};

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// The local memory address that libgcm gives a game process.
const LOCAL: u64 = 0xC000_0000;

/// One probe: its name, the loops it times, its done word, each loop's
/// accesses between its two loads of H with the step of its site offset,
/// and each loop's count of `mulld`. An empty count list means 40 for
/// every loop.
type Probe = (
    &'static str,
    usize,
    u64,
    &'static [&'static [u32]],
    &'static [usize],
);

/// `nop`.
const NOP: u32 = 0x6000_0000;
/// `addis r25,r25,1`, `rlwinm r25,r25,0,13,31`: no site.
const AN: [u32; 2] = [0x3f39_0001, 0x5739_037e];
/// `addis r20,r20,2`, `rlwinm r20,r20,0,13,31`: the next M site.
const AM: [u32; 2] = [0x3e94_0002, 0x5694_037e];
/// `addi r26,r26,8192`, `rlwinm r26,r26,0,17,31`: the next J site.
const AJ: [u32; 2] = [0x3b5a_2000, 0x575a_047e];
/// `lwzx r16,r21,r20` and `lwzx r16,r23,r26`: a load of the site.
const L1M: u32 = 0x7e15_a02e;
const L1J: u32 = 0x7e17_d02e;
/// `lwzx r16,r22,r20` and `lwzx r16,r24,r26`: a load 2 KB on.
const L2M: u32 = 0x7e16_a02e;
const L2J: u32 = 0x7e18_d02e;
/// `stwx r11,r21,r20` and `stwx r11,r23,r26`: a store to the site.
const S1M: u32 = 0x7d75_a12e;
const S1J: u32 = 0x7d77_d12e;
/// `stwx r11,r22,r20` and `stwx r11,r24,r26`: a store 2 KB on.
const S2M: u32 = 0x7d76_a12e;
const S2J: u32 = 0x7d78_d12e;
/// `dcbt r21,r20` and `dcbt r23,r26`: a touch of the site.
const C1M: u32 = 0x7c15_a22c;
const C1J: u32 = 0x7c17_d22c;
/// `dcbt r22,r20` and `dcbt r24,r26`: a touch 2 KB on.
const C2M: u32 = 0x7c16_a22c;
const C2J: u32 = 0x7c18_d22c;

const SINGLE: Probe = (
    "ppu_issue_derat_inhibited",
    12,
    0x5050_4349,
    &[
        &[NOP, NOP, AN[0], AN[1]],
        &[L1M, NOP, AM[0], AM[1]],
        &[L1J, NOP, AJ[0], AJ[1]],
        &[S1M, NOP, AM[0], AM[1]],
        &[S1J, NOP, AJ[0], AJ[1]],
        &[C1M, NOP, AM[0], AM[1]],
        &[C1J, NOP, AJ[0], AJ[1]],
        &[L1M, S2M, AM[0], AM[1]],
        &[L1J, S2J, AJ[0], AJ[1]],
        &[C1M, L2M, AM[0], AM[1]],
        &[C1J, L2J, AJ[0], AJ[1]],
        &[NOP, NOP, AN[0], AN[1]],
    ],
    &[],
);

/// No row uses the last three loops of this probe. Two of them time two
/// cancelled touches of one block and disagree, and the third runs the
/// base loop again 38 cycles slower than at first.
const PAIRS: Probe = (
    "ppu_issue_derat_inhibited_pairs",
    14,
    0x5050_4950,
    &[
        &[NOP, NOP, AN[0], AN[1]],
        &[S1M, NOP, AM[0], AM[1]],
        &[S1J, NOP, AJ[0], AJ[1]],
        &[S1M, S2M, AM[0], AM[1]],
        &[S1J, S2J, AJ[0], AJ[1]],
        &[C1M, NOP, AM[0], AM[1]],
        &[C1J, NOP, AJ[0], AJ[1]],
        &[S1M, C2M, AM[0], AM[1]],
        &[S1J, C2J, AJ[0], AJ[1]],
        &[C1M, S2M, AM[0], AM[1]],
        &[C1J, S2J, AJ[0], AJ[1]],
        &[C1M, C2M, AM[0], AM[1]],
        &[C1J, C2J, AJ[0], AJ[1]],
        &[NOP, NOP, AN[0], AN[1]],
    ],
    &[],
);

const TOUCHES: Probe = (
    "ppu_issue_derat_cancelled_touch",
    10,
    0x5050_4354,
    &[
        &[NOP, NOP, NOP, AN[0], AN[1]],
        &[C1M, C2M, NOP, AM[0], AM[1]],
        &[C1J, C2J, NOP, AJ[0], AJ[1]],
        &[C1M, C2M, C1M, AM[0], AM[1]],
        &[C1J, C2J, C1J, AJ[0], AJ[1]],
        &[S1M, C2M, C1M, AM[0], AM[1]],
        &[S1J, C2J, C1J, AJ[0], AJ[1]],
        &[C1M, NOP, NOP, AM[0], AM[1]],
        &[C1J, NOP, NOP, AJ[0], AJ[1]],
        &[NOP, NOP, NOP, AN[0], AN[1]],
    ],
    &[],
);

/// Loops 1 to 4 of this probe compare with one another, since its first
/// loop ran in a warm-up tail.
const MIXED: Probe = (
    "ppu_issue_derat_cancelled_mixed",
    6,
    0x5050_434D,
    &[
        &[NOP, NOP, NOP, AN[0], AN[1]],
        &[C1M, S2M, C1M, AM[0], AM[1]],
        &[C1J, S2J, C1J, AJ[0], AJ[1]],
        &[C1M, S2M, NOP, AM[0], AM[1]],
        &[C1J, S2J, NOP, AJ[0], AJ[1]],
        &[NOP, NOP, NOP, AN[0], AN[1]],
    ],
    &[],
);

/// `sync` and `eieio`.
const SYNC: u32 = 0x7c00_04ac;
const EIEIO: u32 = 0x7c00_06ac;

const STORE_DONE: Probe = (
    "ppu_issue_inhibited_store_done",
    14,
    0x5050_4953,
    &[
        &[NOP, NOP, AN[0], AN[1]],
        &[L1J, NOP, AJ[0], AJ[1]],
        &[L1M, S2M, AM[0], AM[1]],
        &[L1M, S2J, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, S2M, AM[0], AM[1], AJ[0], AJ[1]],
        &[NOP, SYNC, AJ[0], AJ[1]],
        &[S1J, SYNC, AJ[0], AJ[1]],
        &[NOP, EIEIO, AJ[0], AJ[1]],
        &[S1J, EIEIO, AJ[0], AJ[1]],
        &[L1M, S2M, AM[0], AM[1]],
        &[L1M, S2M, AM[0], AM[1]],
        &[NOP, NOP, AN[0], AN[1]],
        &[S1M, NOP, AM[0], AM[1]],
        &[NOP, NOP, AN[0], AN[1]],
    ],
    &[40, 40, 40, 40, 40, 40, 40, 40, 40, 20, 80, 20, 20, 40],
);

const STORE_ORDER: Probe = (
    "ppu_issue_inhibited_store_order",
    18,
    0x5050_494F,
    &[
        &[NOP, NOP, NOP, AN[0], AN[1], AN[0], AN[1]],
        &[L1J, NOP, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1M, NOP, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1M, NOP, S2M, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1M, SYNC, S2M, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1M, EIEIO, S2M, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, NOP, S2M, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, SYNC, S2M, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, EIEIO, S2M, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1M, SYNC, S2J, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1M, EIEIO, S2J, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, SYNC, S2J, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, EIEIO, S2J, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, NOP, S2J, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1M, SYNC, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, SYNC, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1M, EIEIO, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[NOP, NOP, NOP, AN[0], AN[1], AN[0], AN[1]],
    ],
    &[],
);

/// `addi r9,r8,1`: independent of every other instruction of a pass.
const ADDI: u32 = 0x3928_0001;

/// Both sites' steps.
const AMJ: [u32; 4] = [AM[0], AM[1], AJ[0], AJ[1]];

/// A load, `N - 6` [`ADDI`], a store and both sites' steps.
const fn gap<const N: usize>(load: u32, store: u32) -> [u32; N] {
    let mut w = [ADDI; N];
    w[0] = load;
    w[N - 5] = store;
    let mut i = 0;
    while i < 4 {
        w[N - 4 + i] = AMJ[i];
        i += 1;
    }
    w
}

/// Loop 1 of the gap probe: a `nop`, 512 [`ADDI`], a `nop` and no site's
/// steps twice, as the probe's `loop_base_512`.
const BASE_512: [u32; 518] = {
    let mut w = gap::<518>(NOP, NOP);
    let mut i = 0;
    while i < 4 {
        w[514 + i] = AN[i % 2];
        i += 1;
    }
    w
};

const STORE_GAP: Probe = (
    "ppu_issue_inhibited_store_gap",
    27,
    0x5050_4947,
    &[
        &[NOP, NOP, AN[0], AN[1], AN[0], AN[1]],
        &BASE_512,
        &gap::<6>(L1M, NOP),
        &gap::<518>(L1M, NOP),
        &gap::<6>(L1J, NOP),
        &gap::<518>(L1J, NOP),
        &gap::<6>(L1M, S2M),
        &gap::<14>(L1M, S2M),
        &gap::<38>(L1M, S2M),
        &gap::<134>(L1M, S2M),
        &gap::<518>(L1M, S2M),
        &gap::<6>(L1J, S2J),
        &gap::<14>(L1J, S2J),
        &gap::<38>(L1J, S2J),
        &gap::<134>(L1J, S2J),
        &gap::<518>(L1J, S2J),
        &gap::<6>(L1J, S2M),
        &gap::<14>(L1J, S2M),
        &gap::<38>(L1J, S2M),
        &gap::<134>(L1J, S2M),
        &gap::<518>(L1J, S2M),
        &gap::<6>(L1M, S2J),
        &gap::<14>(L1M, S2J),
        &gap::<38>(L1M, S2J),
        &gap::<134>(L1M, S2J),
        &gap::<518>(L1M, S2J),
        &[NOP, NOP, AN[0], AN[1], AN[0], AN[1]],
    ],
    &[],
);

/// 32 [`ADDI`].
const G32: [u32; 32] = [ADDI; 32];

const STORE_PENDING: Probe = (
    "ppu_issue_inhibited_store_pending",
    12,
    0x5050_4950,
    &[
        &[NOP, NOP, NOP, NOP, AN[0], AN[1], AN[0], AN[1]],
        &[L1J, NOP, SYNC, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, S2J, SYNC, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[
            NOP, G32[0], G32[1], G32[2], G32[3], G32[4], G32[5], G32[6], G32[7], G32[8], G32[9],
            G32[10], G32[11], G32[12], G32[13], G32[14], G32[15], G32[16], G32[17], G32[18],
            G32[19], G32[20], G32[21], G32[22], G32[23], G32[24], G32[25], G32[26], G32[27],
            G32[28], G32[29], G32[30], G32[31], L1J, SYNC, AM[0], AM[1], AJ[0], AJ[1],
        ],
        &[
            S1J, G32[0], G32[1], G32[2], G32[3], G32[4], G32[5], G32[6], G32[7], G32[8], G32[9],
            G32[10], G32[11], G32[12], G32[13], G32[14], G32[15], G32[16], G32[17], G32[18],
            G32[19], G32[20], G32[21], G32[22], G32[23], G32[24], G32[25], G32[26], G32[27],
            G32[28], G32[29], G32[30], G32[31], L1J, SYNC, AM[0], AM[1], AJ[0], AJ[1],
        ],
        &[C1M, L1M, S2M, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[C1M, L1M, NOP, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, S2J, NOP, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1M, S2M, NOP, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1J, NOP, NOP, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[L1M, NOP, NOP, NOP, AM[0], AM[1], AJ[0], AJ[1]],
        &[NOP, NOP, NOP, NOP, AN[0], AN[1], AN[0], AN[1]],
    ],
    &[],
);

/// The fastest run of each loop of `probe`, in core cycles per iteration.
fn console_cycles(probe: &Probe) -> Vec<f64> {
    let &(name, loops, done, _, _) = probe;
    let path = cellgov_micro_suite::required_capture!(name, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * loops + 6), "{name}");
    let words: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    let tail = &words[2 * loops..];
    assert_eq!(
        tail,
        [0, LOCAL, 0, 9, u64::from(ITERATIONS_LOG2), done],
        "{name}: rsxInit, local memory, alignment, runs, iterations and the done word"
    );
    (0..loops)
        .map(|k| (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64)
        .collect()
}

/// `ld r11,0(r12)`, `add r12,r10,r11`: the L1-held line H.
const P: [u32; 2] = [0xe96c_0000, 0x7d8a_5a14];
/// `mulld r12,r12,r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;

/// Where the replay places H's buffer A, 64 KB aligned as the probe's.
/// H's block is in ERAT class 0, which no M or J block uses.
const A: u64 = 0x80_0000;

/// The M and J sites and the second access's offset, as the probes
/// place them in local memory.
const M_SITE: u64 = 0x10_3000;
const J_SITE: u64 = 0x20_1000;
const SECOND: u64 = 0x800;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, A + 5 * 128),
    Seed::Gpr(12, A + 5 * 128),
    Seed::Gpr(15, 1),
    Seed::Gpr(20, 0),
    Seed::Gpr(21, LOCAL + M_SITE),
    Seed::Gpr(22, LOCAL + M_SITE + SECOND),
    Seed::Gpr(23, LOCAL + J_SITE),
    Seed::Gpr(24, LOCAL + J_SITE + SECOND),
    Seed::Gpr(25, 0),
    Seed::Gpr(26, 0),
    // Sizes the replay's memory past A.
    Seed::Ring(30, 0x100_0000, 0x1_0000, false),
    // The M sites reach 1 MB + 396 KB into local memory and the J sites
    // 2 MB + 30 KB.
    Seed::Inhibited(LOCAL, 0x30_0000),
];

/// No sibling: the loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// The iterations that each replay times. The same number of iterations
/// runs first, to warm the caches. The warm iterations leave the J blocks
/// in the ERAT, as the probe's earlier runs do.
const ITERATIONS: u64 = 32;

/// CellGov's cycles per iteration for loop `k` of `probe`.
fn cellgov_cycles(probe: &Probe, k: usize) -> f64 {
    let chain = probe.4.get(k).copied().unwrap_or(40);
    let mut words = [&P[..], probe.3[k], &P, &vec![MULLD; chain]].concat();
    words.push(0x4200_0000 | ((4 * words.len() as u32).wrapping_neg() & 0xfffc));
    let r = Replay {
        loop_index: k,
        words: Box::leak(words.into_boxed_slice()),
        seeds: SEEDS,
    };
    replay_beside_for(&r, 0, &ALONE, ITERATIONS).expect("the loop replays")
}

/// The most cycles per iteration by which the console's difference of two
/// loops may lie from CellGov's.
const GAP: f64 = 4.0;

/// What a row's constants charge.
#[derive(Clone, Copy)]
enum Charge {
    Zero,
    /// One store's or one cancelled touch's miss that a store took.
    Block,
    /// One load's miss.
    Load,
    /// A store that leaves after the older load's data returns.
    StoreAfterLoad,
    /// That many cancelled touches' misses.
    Touches(u32),
}

impl Charge {
    fn cycles(self) -> f64 {
        match self {
            Self::Zero => 0.0,
            Self::Block => PPU_CACHE_OP_DERAT_MISS_CYCLES as f64,
            Self::Load => PPU_DERAT_MISS_CYCLES as f64,
            Self::StoreAfterLoad => PPU_STORE_DRAIN_CYCLES as f64,
            Self::Touches(n) => f64::from(n) * PPU_CANCELLED_TOUCH_DERAT_MISS_CYCLES as f64,
        }
    }
}

/// One case: its name, the probe, the loop, the loop it compares with,
/// and the constants' charge.
type Row = (&'static str, &'static Probe, usize, usize, Charge);

/// The rows follow the order of their names.
const ROWS: [Row; 18] = [
    (
        "a cancelled touch after a store, held",
        &PAIRS,
        8,
        0,
        Charge::Zero,
    ),
    (
        "a cancelled touch after a store, missed",
        &PAIRS,
        7,
        0,
        Charge::Block,
    ),
    (
        "a cancelled touch after a store that followed a cancelled touch, held",
        &MIXED,
        2,
        4,
        Charge::Zero,
    ),
    (
        "a cancelled touch after a store that followed a cancelled touch, missed",
        &MIXED,
        1,
        3,
        Charge::Zero,
    ),
    ("a cancelled touch, held", &PAIRS, 6, 0, Charge::Touches(1)),
    (
        "a cancelled touch, missed",
        &PAIRS,
        5,
        0,
        Charge::Touches(1),
    ),
    ("a load", &SINGLE, 1, 2, Charge::Load),
    (
        "a load, then a store to its block, held",
        &SINGLE,
        8,
        2,
        Charge::StoreAfterLoad,
    ),
    ("a store", &PAIRS, 1, 2, Charge::Block),
    (
        "a store after a cancelled touch, held",
        &PAIRS,
        10,
        0,
        Charge::Zero,
    ),
    (
        "a store after a cancelled touch, missed",
        &PAIRS,
        9,
        0,
        Charge::Touches(1),
    ),
    (
        "a store and two cancelled touches, held",
        &TOUCHES,
        6,
        0,
        Charge::Zero,
    ),
    (
        "a store and two cancelled touches, missed",
        &TOUCHES,
        5,
        0,
        Charge::Block,
    ),
    (
        "a store, then a store to its block",
        &PAIRS,
        3,
        4,
        Charge::Block,
    ),
    (
        "three cancelled touches, held",
        &TOUCHES,
        4,
        0,
        Charge::Touches(3),
    ),
    (
        "three cancelled touches, missed",
        &TOUCHES,
        3,
        0,
        Charge::Touches(3),
    ),
    (
        "two cancelled touches, held",
        &TOUCHES,
        2,
        0,
        Charge::Touches(2),
    ),
    (
        "two cancelled touches, missed",
        &TOUCHES,
        1,
        0,
        Charge::Touches(2),
    ),
];

/// The probes whose every loop CellGov replays whole.
const WHOLE: [&Probe; 5] = [
    &SINGLE,
    &STORE_DONE,
    &STORE_ORDER,
    &STORE_GAP,
    &STORE_PENDING,
];

/// The largest share of a loop's fastest console run by which CellGov's
/// cycles may lie from it. A load of local memory alone takes 1563 to
/// 1614 cycles a pass on the console, by its address, and CellGov 1583.
const WHOLE_GAP: f64 = 0.03;

#[test]
fn each_loop_of_the_local_memory_load_probes_replays_within_three_percent_of_the_console() {
    let mut misses = Vec::new();
    for probe in WHOLE {
        let console = console_cycles(probe);
        assert_eq!(console.len(), probe.1, "{}", probe.0);
        for (k, &console) in console.iter().enumerate() {
            let cellgov = cellgov_cycles(probe, k);
            if (cellgov - console).abs() > WHOLE_GAP * console {
                misses.push(format!(
                    "loop {k} of {}: the console takes {console:.2} cycles a pass, CellGov \
                     {cellgov:.2}",
                    probe.0
                ));
            }
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn each_inhibited_access_waits_for_the_erat_as_the_console_does() {
    let console: Vec<(&str, Vec<f64>)> = [&SINGLE, &PAIRS, &TOUCHES, &MIXED]
        .into_iter()
        .map(|p| (p.0, console_cycles(p)))
        .collect();
    for (name, probe, k, base, charge) in ROWS {
        let cycles = &console
            .iter()
            .find(|c| c.0 == probe.0)
            .expect("the probe's capture")
            .1;
        let console = cycles[k] - cycles[base];
        let charge = charge.cycles();
        assert!(
            (console - charge).abs() <= GAP,
            "{name}: loops {k} and {base}: the console adds {console:.2} cycles, CellGov \
             {charge}, more than {GAP} apart",
        );
    }
}

#[test]
fn the_issue_model_replays_each_inhibited_access_s_erat_wait_as_the_console_does() {
    let mut misses = Vec::new();
    for (name, probe, k, base, _) in ROWS {
        let cycles = console_cycles(probe);
        let console = cycles[k] - cycles[base];
        let cellgov = cellgov_cycles(probe, k) - cellgov_cycles(probe, base);
        if (cellgov - console).abs() > GAP {
            misses.push(format!(
                "{name}: loops {k} and {base} of {}: the console adds {console:.2} cycles, \
                 CellGov's replay {cellgov:.2}",
                probe.0
            ));
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

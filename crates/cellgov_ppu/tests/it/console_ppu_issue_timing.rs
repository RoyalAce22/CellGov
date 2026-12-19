//! CellGov's PPU timing against the `ppu_issue_timing` and
//! `ppu_issue_table` console captures.
//!
//! The `ppu_issue_timing` probe times twenty-three loops with `mftb`, five
//! runs each. `the_recorded_constants_are_the_captures` derives again each
//! constant of `cellgov_ps3_abi::hw::ppu_issue` that is a fastest run of
//! this capture. `the_issue_model_times_each_loop_within_the_console_s_spread`
//! runs loops 0 to 19 through the execution unit and its issue model. It
//! holds each loop's cycles an iteration no more than the capture's
//! resolution below the fastest run and no farther above it than the
//! slowest run, except the loops `RESIDUALS` names. Loops 20 to 22 run
//! beside a busy second hardware thread.
//! `the_issue_model_times_each_loop_beside_a_busy_sibling_just_below_the_console_s_window`
//! replays them beside a second PPU unit that runs the probe's sibling
//! loop, and holds each below the window by no more than its
//! `SIBLING_RESIDUALS` bound.
//!
//! The `ppu_issue_table` probe times twenty-one more loops the same way,
//! one per latency the model takes from the handbook's instruction table.
//! `the_issue_model_times_each_table_loop_within_the_console_s_spread`
//! replays them.

use cellgov_core::{Runtime, RuntimeMode};
use cellgov_exec::UnitStatus;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_issue::*;
use cellgov_time::Budget;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_timing";

/// log2 of each loop's iterations on the console, from the probe's
/// header.
const ITERATIONS_LOG2: [u32; 23] = [
    20, 20, 20, 18, 16, 18, 18, 18, 20, 20, 20, 17, 15, 12, 18, 20, 20, 20, 20, 12, 20, 20, 17,
];

/// The payload's word 55 when the probe wrote every word.
const DONE: u64 = 0x5050_4954;

/// The console's payload as big-endian words.
fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 448);
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words[55], DONE, "the probe wrote every word");
    assert_eq!(words[54], 5, "five runs a loop");
    assert_eq!(words[47], 0, "the sibling thread was created");
    assert_ne!(words[48], u64::MAX, "the sibling thread ran");
    assert_eq!(words[50], 0, "the sibling thread joined");
    assert_eq!(
        words[51], 0x5157,
        "the sibling thread exited through its own path"
    );
    words
}

/// Loop `k`'s fastest run, in core cycles an iteration, unrounded.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2[k]) as f64
}

/// Loop `k`'s slowest run, in core cycles an iteration.
fn console_slowest(words: &[u64], k: usize) -> f64 {
    (words[2 * k + 1] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2[k]) as f64
}

/// One timebase tick over loop `k`'s iterations, in cycles an iteration.
fn loop_tick(k: usize) -> f64 {
    tick_per((1u64 << ITERATIONS_LOG2[k]) as f64)
}

/// The cycles the handbook's divide formula gives the probe's `divd` of
/// `0x1_2345_6789` by 1: 32 more leading zeros in the divisor, so 17
/// iterations, `(1 + 17 + 1) x 2`.
const PROBE_DIVD_FORMULA_CYCLES: u64 = 38;

fn round(v: f64) -> u64 {
    v.round() as u64
}

#[test]
fn the_recorded_constants_are_the_captures() {
    let w = console_words();
    assert_eq!(w[46], cellgov_ps3_abi::hw::ppu::CELL_PPU_TIMEBASE_HZ);

    // At 40 cycles a tick the three steadiest loops read whole cycles to
    // half a percent; at 39 or 41 the empty loop does not.
    for k in [0, 1, 11] {
        let c = console_cycles(&w, k);
        assert!(
            (c - c.round()).abs() / c < 0.005,
            "loop {k} reads {c} cycles"
        );
    }
    for ratio in [39, 41] {
        let c = (w[0] * ratio) as f64 / (1u64 << ITERATIONS_LOG2[0]) as f64;
        assert!(
            (c - c.round()).abs() / c > 0.01,
            "at {ratio} the empty loop reads {c} cycles"
        );
    }

    let per = |k: usize, n: f64| round(console_cycles(&w, k) / n);
    assert_eq!(per(0, 1.0), PPU_TAKEN_BRANCH_FETCH_CYCLES);
    // Eight not-taken branches and the loop's taken one.
    assert_eq!(
        round((console_cycles(&w, 15) - PPU_TAKEN_BRANCH_FETCH_CYCLES as f64) / 8.0),
        PPU_NOT_TAKEN_BRANCH_FETCH_CYCLES,
    );
    assert_eq!(per(2, 8.0), PPU_FX_LATENCY_CYCLES);
    assert_eq!(per(3, 8.0), PPU_MULLD_LATENCY_CYCLES);
    assert_eq!(
        per(4, 4.0) - PROBE_DIVD_FORMULA_CYCLES,
        PPU_DIVIDE_REFETCH_CYCLES
    );
    assert_eq!(per(5, 8.0), PPU_FP_LATENCY_CYCLES);
    assert_eq!(per(6, 8.0), PPU_FP_LATENCY_CYCLES);
    assert_eq!(per(7, 8.0), PPU_VMX_FLOAT_LATENCY_CYCLES);
    assert_eq!(per(11, 8.0), PPU_L1_LOAD_USE_CYCLES);
    assert_eq!(per(12, 8.0), PPU_L2_LOAD_USE_CYCLES);
    assert_eq!(per(13, 8.0), PPU_MEMORY_LOAD_USE_CYCLES);
    assert_eq!(per(14, 4.0), PPU_LOAD_HIT_STORE_CYCLES);
    assert_eq!((per(1, 1.0), per(20, 1.0)), PPU_SMT_INDEPENDENT_ADDI_CYCLES);
    assert_eq!((per(2, 1.0), per(21, 1.0)), PPU_SMT_DEPENDENT_ADD_CYCLES);
    assert_eq!((per(11, 1.0), per(22, 1.0)), PPU_SMT_L1_CHASE_CYCLES);
}

/// Where each replay places its loop, its one data line and its rings. A
/// [`replay_at`] starts its loop `offset` bytes past `CODE`.
const CODE: u64 = 0x1000;
pub(crate) const ONE_LINE: u64 = 0x2000;
const L1_RING: u64 = 0x1_0000;
const L2_RING: u64 = 0x2_0000;
const MEM_RING: u64 = 0x10_0000;
const LINE: u64 = 128;

/// Iterations a replay times. It runs as many before them, which warm
/// the caches and the branch history the way the probe's earlier runs
/// warm the console's.
const REPLAY_ITERATIONS: u64 = 512;

/// Iterations a replay beside a sibling times, for a caller that reads
/// only the loop's cycles. Over every such replay the tests run, it
/// moves the loop's cycles an iteration by at most 0.14% from
/// `REPLAY_ITERATIONS`.
const BESIDE_ITERATIONS: u64 = 128;

/// A register a replay seeds before its loop.
#[derive(Clone, Copy)]
pub(crate) enum Seed {
    Gpr(usize, u64),
    Fpr(usize, u64),
    /// A GPR holding the head of a ring of `bytes` at `base`, shuffled or
    /// strided as the probe builds it.
    Ring(usize, u64, u64, bool),
    /// A GPR holding the first of these lines. Doubleword 1 of each line
    /// holds the next line's address, and the last line's holds the first.
    Links(usize, &'static [u64]),
    /// The GPR that counts the loop's iterations down, for a loop that
    /// does not count in CTR.
    Counter(usize),
    /// A zero-filled caching-inhibited region of `bytes` at `base`, as
    /// RSX local memory is for a game process. It lies above the ring
    /// and the loop.
    Inhibited(u64, usize),
}

const ONE: u64 = 0x3FF0_0000_0000_0000;

/// One loop of the probe: its body as `powerpc64-ps3-elf-objdump` of the
/// built image prints it, from the aligned label through the `bdnz`, and
/// the registers the body reads.
pub(crate) struct Replay {
    pub(crate) loop_index: usize,
    pub(crate) words: &'static [u32],
    pub(crate) seeds: &'static [Seed],
}

pub(crate) const BDNZ_8: u32 = 0x4200_ffe0;

/// Half the window a `sync` closes an L2 congruence class for after two
/// `dcbf` of modified lines in it, as the `ppu_issue_store_class_sep`
/// capture times it (135 to 176 cycles an iteration). A step in cycles an
/// iteration above it waits for a closed class, and a step below it does
/// not.
pub(crate) const CLASS_WINDOW_HALF: f64 = 75.0;

const REPLAYS: [Replay; 20] = [
    Replay {
        loop_index: 0,
        words: &[0x4200_0000],
        seeds: &[],
    },
    Replay {
        loop_index: 1,
        words: &[
            0x39ce_0001,
            0x39ef_0001,
            0x3a10_0001,
            0x3a31_0001,
            0x3a52_0001,
            0x3a73_0001,
            0x3a94_0001,
            0x3ab5_0001,
            BDNZ_8,
        ],
        seeds: &[],
    },
    Replay {
        loop_index: 2,
        words: &eight_then_bdnz(0x7d29_7a14),
        seeds: &[Seed::Gpr(9, 1), Seed::Gpr(15, 3)],
    },
    Replay {
        loop_index: 3,
        words: &eight_then_bdnz(0x7d29_79d2),
        seeds: &[Seed::Gpr(9, 7), Seed::Gpr(15, 1)],
    },
    Replay {
        loop_index: 4,
        words: &[
            0x7d29_7bd2,
            0x7d29_7bd2,
            0x7d29_7bd2,
            0x7d29_7bd2,
            0x4200_fff0,
        ],
        seeds: &[Seed::Gpr(9, 0x1_2345_6789), Seed::Gpr(15, 1)],
    },
    Replay {
        loop_index: 5,
        words: &eight_then_bdnz(0xfc00_602a),
        seeds: &[Seed::Fpr(0, ONE), Seed::Fpr(12, 0)],
    },
    Replay {
        loop_index: 6,
        words: &eight_then_bdnz(0xfc00_603a),
        seeds: &[Seed::Fpr(0, ONE), Seed::Fpr(12, 0)],
    },
    Replay {
        loop_index: 7,
        words: &eight_then_bdnz(0x1042_180a),
        seeds: &[],
    },
    Replay {
        loop_index: 8,
        words: &[
            0x39ce_0001,
            0xea48_0000,
            0x39ef_0001,
            0xea68_0008,
            0x3a10_0001,
            0xea88_0010,
            0x3a31_0001,
            0xeaa8_0018,
            BDNZ_8,
        ],
        seeds: &[Seed::Gpr(8, ONE_LINE)],
    },
    Replay {
        loop_index: 9,
        words: &[
            0x39ce_0001,
            0xfc21_282a,
            0x39ef_0001,
            0xfc42_282a,
            0x3a10_0001,
            0xfc63_282a,
            0x3a31_0001,
            0xfc84_282a,
            BDNZ_8,
        ],
        seeds: &[
            Seed::Fpr(1, ONE),
            Seed::Fpr(2, ONE),
            Seed::Fpr(3, ONE),
            Seed::Fpr(4, ONE),
            Seed::Fpr(5, 0),
        ],
    },
    Replay {
        loop_index: 10,
        words: &[
            0xfc21_482a,
            0xfc42_482a,
            0xfc63_482a,
            0xfc84_482a,
            0xfca5_482a,
            0xfcc6_482a,
            0xfce7_482a,
            0xfd08_482a,
            BDNZ_8,
        ],
        seeds: &[
            Seed::Fpr(1, ONE),
            Seed::Fpr(2, ONE),
            Seed::Fpr(3, ONE),
            Seed::Fpr(4, ONE),
            Seed::Fpr(5, ONE),
            Seed::Fpr(6, ONE),
            Seed::Fpr(7, ONE),
            Seed::Fpr(8, ONE),
            Seed::Fpr(9, 0),
        ],
    },
    Replay {
        loop_index: 11,
        words: &eight_then_bdnz(0xe884_0000),
        seeds: &[Seed::Ring(4, L1_RING, 16 * 1024, false)],
    },
    Replay {
        loop_index: 12,
        words: &eight_then_bdnz(0xe884_0000),
        seeds: &[Seed::Ring(4, L2_RING, 256 * 1024, true)],
    },
    Replay {
        loop_index: 13,
        words: &eight_then_bdnz(0xe884_0000),
        seeds: &[Seed::Ring(4, MEM_RING, 8 * 1024 * 1024, true)],
    },
    Replay {
        loop_index: 14,
        words: &[
            0xf927_0000,
            0xe927_0000,
            0xf927_0000,
            0xe927_0000,
            0xf927_0000,
            0xe927_0000,
            0xf927_0000,
            0xe927_0000,
            BDNZ_8,
        ],
        seeds: &[Seed::Gpr(9, 5), Seed::Gpr(7, ONE_LINE)],
    },
    Replay {
        loop_index: 15,
        words: &[
            0x2c2e_0000,
            0x4082_0004,
            0x2c2e_0000,
            0x4082_0004,
            0x2c2e_0000,
            0x4082_0004,
            0x2c2e_0000,
            0x4082_0004,
            0x2c2e_0000,
            0x4082_0004,
            0x2c2e_0000,
            0x4082_0004,
            0x2c2e_0000,
            0x4082_0004,
            0x2c2e_0000,
            0x4082_0004,
            0x4200_ffc0,
        ],
        seeds: &[Seed::Gpr(14, 0)],
    },
    Replay {
        loop_index: 16,
        words: &eight_then_bdnz(0x4800_0004),
        seeds: &[],
    },
    Replay {
        loop_index: 17,
        words: &LCG_LOOP,
        seeds: &[
            Seed::Gpr(14, 1),
            Seed::Gpr(16, 0x5851_f42d),
            Seed::Gpr(9, 0),
            Seed::Gpr(3, 0),
        ],
    },
    Replay {
        loop_index: 18,
        words: &LCG_LOOP,
        seeds: &[
            Seed::Gpr(14, 1),
            Seed::Gpr(16, 0x5851_f42d),
            Seed::Gpr(9, 0),
            Seed::Gpr(3, 1),
        ],
    },
    // The probe's loop of calls: the eight argument registers, the
    // syscall number, `sc`, then the count in r31.
    Replay {
        loop_index: 19,
        words: &[
            0x3860_0000,
            0x3880_0000,
            0x38a0_0000,
            0x38c0_0000,
            0x38e0_0000,
            0x3900_0000,
            0x3920_0000,
            0x3940_0000,
            0x3960_0093,
            0x4400_0002,
            0x2c3f_0001,
            0x3bff_ffff,
            0x4082_ffd0,
        ],
        seeds: &[Seed::Counter(31)],
    },
];

/// The probe whose console capture times the table loops.
const TABLE: &str = "ppu_issue_table";

/// log2 of each `ppu_issue_table` loop's iterations on the console, from
/// the probe's header.
const TABLE_ITERATIONS_LOG2: [u32; 21] = [
    20, 18, 18, 16, 16, 16, 16, 16, 16, 16, 16, 16, 18, 18, 18, 18, 18, 18, 18, 16, 18,
];

/// The `ppu_issue_table` payload's word 44 when the probe wrote every
/// word.
const TABLE_DONE: u64 = 0x5050_5442;

/// The `ppu_issue_table` capture's payload as big-endian words.
fn table_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(TABLE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 360);
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words[44], TABLE_DONE, "the probe wrote every word");
    assert_eq!(words[43], 5, "five runs a loop");
    words
}

const BDNZ_4: u32 = 0x4200_fff0;

/// The `ppu_issue_table` probe's loops, one per table latency.
const TABLE_REPLAYS: [Replay; 21] = [
    Replay {
        loop_index: 0,
        words: &[0x4200_0000],
        seeds: &[],
    },
    Replay {
        loop_index: 1,
        words: &eight_then_bdnz(0x1d29_0001),
        seeds: &[Seed::Gpr(9, 7)],
    },
    Replay {
        loop_index: 2,
        words: &eight_then_bdnz(0x7d29_79d6),
        seeds: &[Seed::Gpr(9, 7), Seed::Gpr(15, 1)],
    },
    Replay {
        loop_index: 3,
        words: &four_then_bdnz(0x7d29_7bd6),
        seeds: &[Seed::Gpr(9, 0x7fff_ffff), Seed::Gpr(15, 1)],
    },
    Replay {
        loop_index: 4,
        words: &four_then_bdnz(0x7d29_7bd2),
        seeds: &[Seed::Gpr(9, 0x7fff_ffff_ffff_ffff), Seed::Gpr(15, 1)],
    },
    Replay {
        loop_index: 5,
        words: &four_then_bdnz(0xfc00_0024),
        seeds: &[Seed::Fpr(0, ONE)],
    },
    Replay {
        loop_index: 6,
        words: &four_then_bdnz(0xfc00_002c),
        seeds: &[Seed::Fpr(0, ONE)],
    },
    Replay {
        loop_index: 7,
        words: &eight_then_bdnz(0xfc00_602b),
        seeds: &[Seed::Fpr(0, ONE), Seed::Fpr(12, 0)],
    },
    Replay {
        loop_index: 8,
        words: &eight_then_bdnz(0x5529_003f),
        seeds: &[Seed::Gpr(9, 5)],
    },
    Replay {
        loop_index: 9,
        words: &eight_then_bdnz(0x7d20_0026),
        seeds: &[],
    },
    Replay {
        loop_index: 10,
        words: &eight_then_bdnz(0xfc00_048e),
        seeds: &[],
    },
    Replay {
        loop_index: 11,
        words: &eight_then_bdnz(0x7d2c_42e6),
        seeds: &[],
    },
    Replay {
        loop_index: 12,
        words: &eight_then_bdnz(0x1042_10eb),
        seeds: &[],
    },
    Replay {
        loop_index: 13,
        words: &eight_then_bdnz(0x1042_1880),
        seeds: &[],
    },
    Replay {
        loop_index: 14,
        words: &eight_then_bdnz(0x1042_1848),
        seeds: &[],
    },
    Replay {
        loop_index: 15,
        words: &eight_then_bdnz(0x1040_110a),
        seeds: &[],
    },
    Replay {
        loop_index: 16,
        words: &[0xa9c8_0000, 0xa9e8_0008, 0xaa08_0010, 0xaa28_0018, BDNZ_4],
        seeds: &[Seed::Gpr(8, ONE_LINE)],
    },
    Replay {
        loop_index: 17,
        words: &[0xbf08_0000, 0xbb08_0000, 0x4200_fff8],
        seeds: &[Seed::Gpr(8, ONE_LINE)],
    },
    // Four calls, each to a `blr` the `b` after it skips on the way back.
    Replay {
        loop_index: 18,
        words: &[
            0x4800_0009,
            0x4800_0008,
            0x4e80_0020,
            0x4800_0009,
            0x4800_0008,
            0x4e80_0020,
            0x4800_0009,
            0x4800_0008,
            0x4e80_0020,
            0x4800_0009,
            0x4800_0008,
            0x4e80_0020,
            0x4200_ffd0,
        ],
        seeds: &[],
    },
    Replay {
        loop_index: 19,
        words: &eight_then_bdnz(0x7d4f_f120),
        seeds: &[Seed::Gpr(10, 0x2222_2222)],
    },
    Replay {
        loop_index: 20,
        words: &[
            0xc828_0040,
            0xfc21_602a,
            0xc828_0040,
            0xfc21_602a,
            0xc828_0040,
            0xfc21_602a,
            0xc828_0040,
            0xfc21_602a,
            BDNZ_8,
        ],
        seeds: &[Seed::Gpr(8, ONE_LINE), Seed::Fpr(12, 0)],
    },
];

/// The body of a four-instruction loop: the word four times, then the
/// loop's `bdnz`.
const fn four_then_bdnz(word: u32) -> [u32; 5] {
    [word, word, word, word, BDNZ_4]
}

const LCG_LOOP: [u32; 8] = [
    0x7dce_81d2,
    0x39ce_0001,
    0x79d1_0fe0,
    0x7e31_1838,
    0x2c31_0000,
    0x4182_0008,
    0x3929_0001,
    0x4200_ffe4,
];

/// The body of an eight-instruction loop: the word eight times, then the
/// loop's `bdnz`.
const fn eight_then_bdnz(word: u32) -> [u32; 9] {
    [word, word, word, word, word, word, word, word, BDNZ_8]
}

fn write_u64(mem: &mut GuestMemory, at: u64, v: u64) {
    let range = ByteRange::new(GuestAddr::new(at), 8).expect("range");
    mem.apply_commit(range, &v.to_be_bytes()).expect("mapped");
}

/// The probe's `build_ring`: one doubleword a 128-byte line, linked in
/// order or in its LCG-shuffled order. Returns the head.
fn build_ring(mem: &mut GuestMemory, base: u64, bytes: u64, shuffle: bool) -> u64 {
    let n = (bytes / LINE) as usize;
    let mut order: Vec<u64> = (0..n as u64).collect();
    if shuffle {
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        for i in (1..n).rev() {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let j = ((seed >> 33) % (i as u64 + 1)) as usize;
            order.swap(i, j);
        }
    }
    for i in 0..n {
        let next = base + order[(i + 1) % n] * LINE;
        write_u64(mem, base + order[i] * LINE, next);
    }
    base + order[0] * LINE
}

/// Where a replay places its siblings' loop.
const SIBLING_CODE: u64 = 0x1800;

/// The probe's sibling thread: sixteen independent `addi`, alternating
/// r15 and r16, then its `bdnz`.
const SIBLING_LOOP: [u32; 17] = [
    0x39ef_0001,
    0x3a10_0001,
    0x39ef_0001,
    0x3a10_0001,
    0x39ef_0001,
    0x3a10_0001,
    0x39ef_0001,
    0x3a10_0001,
    0x39ef_0001,
    0x3a10_0001,
    0x39ef_0001,
    0x3a10_0001,
    0x39ef_0001,
    0x3a10_0001,
    0x39ef_0001,
    0x3a10_0001,
    0x4200_ffc0,
];

/// A loop each sibling unit runs from [`SIBLING_CODE`], and the
/// registers it starts with.
pub(crate) struct Sibling {
    pub(crate) words: &'static [u32],
    pub(crate) seeds: &'static [Seed],
}

const PROBE_SIBLING: Sibling = Sibling {
    words: &SIBLING_LOOP,
    seeds: &[],
};

/// Run one replay's loop twice `REPLAY_ITERATIONS` times (alone) or
/// `BESIDE_ITERATIONS` times, one instruction a step, beside `siblings`
/// PPU units that run the probe's sibling loop.
///
/// Returns the cycles an iteration of the second half, or `None` when
/// the unit faults.
pub(crate) fn replay(r: &Replay, siblings: usize) -> Option<f64> {
    replay_beside(r, siblings, &PROBE_SIBLING)
}

/// [`replay`] beside `siblings` PPU units that each run `sibling`. Beside
/// a sibling, the loop runs twice `BESIDE_ITERATIONS` times.
pub(crate) fn replay_beside(r: &Replay, siblings: usize, sibling: &Sibling) -> Option<f64> {
    let iterations = if siblings == 0 {
        REPLAY_ITERATIONS
    } else {
        BESIDE_ITERATIONS
    };
    replay_counted(r, siblings, sibling, iterations, false, CODE).map(|m| m.cycles)
}

/// [`replay_beside`], with the loop run twice `iterations` times.
pub(crate) fn replay_beside_for(
    r: &Replay,
    siblings: usize,
    sibling: &Sibling,
    iterations: u64,
) -> Option<f64> {
    replay_counted(r, siblings, sibling, iterations, false, CODE).map(|m| m.cycles)
}

/// [`replay`] alone, with the loop's first word `offset` bytes past a
/// 32-byte boundary.
pub(crate) fn replay_at(r: &Replay, offset: u64) -> Option<f64> {
    replay_counted(
        r,
        0,
        &PROBE_SIBLING,
        REPLAY_ITERATIONS,
        false,
        CODE + offset,
    )
    .map(|m| m.cycles)
}

/// [`replay`] alone, from a predecoded shadow of the loop, so the unit
/// runs the loop's quickened and fused forms.
pub(crate) fn replay_shadowed(r: &Replay) -> Option<f64> {
    replay_counted(r, 0, &PROBE_SIBLING, REPLAY_ITERATIONS, true, CODE).map(|m| m.cycles)
}

/// The loop's r3 at the exit of a [`replay`] alone.
pub(crate) fn replay_r3(r: &Replay) -> Option<u64> {
    replay_counted(r, 0, &PROBE_SIBLING, REPLAY_ITERATIONS, false, CODE).map(|m| m.r3)
}

/// What [`replay_measured`] times over the loop's second half.
pub(crate) struct Measured {
    /// The loop's cycles an iteration.
    pub(crate) cycles: f64,
    /// The first sibling's own cycles an iteration of its loop, or `None`
    /// with no sibling or none of its iterations in the half.
    pub(crate) sibling_cycles: Option<f64>,
    /// The loop's r3 when it exits.
    pub(crate) r3: u64,
}

/// [`replay_beside`] at `REPLAY_ITERATIONS`, with the first sibling's
/// rate over the same half.
pub(crate) fn replay_measured(r: &Replay, siblings: usize, sibling: &Sibling) -> Option<Measured> {
    replay_counted(r, siblings, sibling, REPLAY_ITERATIONS, false, CODE)
}

/// [`replay_measured`], with the loop run twice `iterations` times.
pub(crate) fn replay_measured_for(
    r: &Replay,
    siblings: usize,
    sibling: &Sibling,
    iterations: u64,
) -> Option<Measured> {
    replay_counted(r, siblings, sibling, iterations, false, CODE)
}

/// [`replay`] alone, with `warm` iterations that warm the loop before the
/// `timed` iterations it times.
pub(crate) fn replay_warmed_for(r: &Replay, warm: u64, timed: u64) -> Option<f64> {
    replay_window(r, 0, &PROBE_SIBLING, warm, timed, false, CODE).map(|m| m.cycles)
}

/// Where [`replay_long_for`] places its loop: past the sibling's code
/// and the one data line.
const LONG_CODE: u64 = 0x4000;

/// [`replay_warmed_for`], with the loop at `LONG_CODE`. A loop of more
/// than 512 words at `CODE` overlaps the sibling's code, and the replay
/// refuses it.
pub(crate) fn replay_long_for(r: &Replay, warm: u64, timed: u64) -> Option<f64> {
    replay_window(r, 0, &PROBE_SIBLING, warm, timed, false, LONG_CODE).map(|m| m.cycles)
}

/// [`replay_measured`], with the loop run twice `iterations` times from
/// `at`. With `shadowed`, the loop's unit runs from a predecoded shadow
/// of the loop.
fn replay_counted(
    r: &Replay,
    siblings: usize,
    sibling: &Sibling,
    iterations: u64,
    shadowed: bool,
    at: u64,
) -> Option<Measured> {
    replay_window(r, siblings, sibling, iterations, iterations, shadowed, at)
}

/// A region of guest memory that a replay writes or that its loop reads
/// as data. Each variant holds the region's first address.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Region {
    /// The siblings' loop at [`SIBLING_CODE`].
    Sibling(u64),
    /// The one data line at [`ONE_LINE`].
    OneLine(u64),
    /// A [`Seed::Ring`].
    Ring(u64),
    /// One line of a [`Seed::Links`].
    Link(u64),
}

/// The region at the lowest address that overlaps a loop of `words`
/// words at `at`, or `None` when the loop overlaps no region.
fn loop_overlap(at: u64, words: usize, seeds: &[Seed], sibling_words: usize) -> Option<Region> {
    let end = at + 4 * words as u64;
    let mut regions = vec![
        (
            Region::Sibling(SIBLING_CODE),
            SIBLING_CODE,
            4 * sibling_words as u64,
        ),
        (Region::OneLine(ONE_LINE), ONE_LINE, LINE),
    ];
    for seed in seeds {
        match *seed {
            Seed::Ring(_, base, bytes, _) => regions.push((Region::Ring(base), base, bytes)),
            Seed::Links(_, lines) => {
                regions.extend(lines.iter().map(|&l| (Region::Link(l), l, LINE)));
            }
            Seed::Gpr(..) | Seed::Fpr(..) | Seed::Counter(_) | Seed::Inhibited(..) => {}
        }
    }
    regions.sort_by_key(|&(_, base, _)| base);
    // Two half-open ranges meet only when the later start is below the
    // earlier end, so an empty region, such as a sibling with no words
    // that the replay never writes, meets no loop.
    regions
        .into_iter()
        .find_map(|(region, base, bytes)| (at.max(base) < end.min(base + bytes)).then_some(region))
}

#[cfg(test)]
mod placement_tests {
    use super::{loop_overlap, replay_warmed_for, Region, Replay, Seed, CODE, LONG_CODE};

    const LINKS: [u64; 2] = [0x3000, 0x3100];
    const LINK_BELOW_RING: [u64; 1] = [0x4100];

    /// The loop's address and words, the sibling's words, the seeds, and
    /// the region the loop overlaps.
    type Row = (u64, usize, usize, &'static [Seed], Option<Region>);

    #[test]
    fn a_loop_overlaps_the_first_region_its_words_reach() {
        let rows: [Row; 11] = [
            (CODE, 512, 17, &[], None),
            (CODE, 513, 0, &[], None),
            (CODE, 513, 17, &[], Some(Region::Sibling(0x1800))),
            (CODE, 0x401, 17, &[], Some(Region::Sibling(0x1800))),
            (CODE + 0xF80, 64, 17, &[], Some(Region::OneLine(0x2000))),
            (CODE + 0x1080, 64, 17, &[], None),
            (
                CODE + 0x2000,
                64,
                17,
                &[Seed::Links(12, &LINKS)],
                Some(Region::Link(0x3000)),
            ),
            (
                CODE + 0x2080,
                33,
                17,
                &[Seed::Links(12, &LINKS)],
                Some(Region::Link(0x3100)),
            ),
            (LONG_CODE, 610, 17, &[], None),
            (
                LONG_CODE,
                610,
                17,
                &[Seed::Ring(9, 0x4900, 128, false)],
                Some(Region::Ring(0x4900)),
            ),
            (
                LONG_CODE,
                610,
                17,
                &[
                    Seed::Ring(9, 0x4900, 128, false),
                    Seed::Links(12, &LINK_BELOW_RING),
                ],
                Some(Region::Link(0x4100)),
            ),
        ];
        for (at, words, sibling_words, seeds, overlap) in rows {
            assert_eq!(
                loop_overlap(at, words, seeds, sibling_words),
                overlap,
                "{words} words at {at:#x} beside {sibling_words} sibling words"
            );
        }
    }

    /// Five hundred and twenty `nop`s: the sibling's words would replace
    /// the last eight, and the loop would still run to its exit.
    static NOPS: [u32; 520] = [0x6000_0000; 520];

    #[test]
    #[should_panic(expected = "overlaps Sibling(1800)")]
    fn a_replay_of_a_loop_over_the_sibling_s_code_panics() {
        let r = Replay {
            loop_index: 99,
            words: &NOPS,
            seeds: &[],
        };
        replay_warmed_for(&r, 0, 1);
    }
}

/// [`replay_counted`], with `warm` iterations before the `timed` ones.
///
/// # Panics
///
/// Panics when the loop overlaps a region the replay writes or the one
/// data line. Data that only a [`Seed::Gpr`] points at is not checked.
/// Place a longer loop with [`replay_long_for`].
fn replay_window(
    r: &Replay,
    siblings: usize,
    sibling: &Sibling,
    warm: u64,
    timed: u64,
    shadowed: bool,
    at: u64,
) -> Option<Measured> {
    let words = r.words;
    if let Some(region) = loop_overlap(at, words.len(), r.seeds, sibling.words.len()) {
        panic!(
            "loop {} of {} words at {at:#x} overlaps {region:x?}",
            r.loop_index,
            words.len()
        );
    }
    let ring_end = r
        .seeds
        .iter()
        .filter_map(|s| match s {
            Seed::Ring(_, base, bytes, _) => Some(base + bytes),
            Seed::Links(_, lines) => lines.iter().max().map(|l| l + LINE),
            _ => None,
        })
        .fold(L1_RING, u64::max);
    let mut mem = GuestMemory::new(ring_end as usize);
    for seed in r.seeds {
        if let Seed::Inhibited(base, bytes) = *seed {
            assert!(base >= ring_end, "the inhibited region lies above the ring");
            mem.install_caching_inhibited_region(base, bytes, "local", PageSize::Page64K)
                .expect("the region installs");
        }
    }
    for (i, w) in words.iter().enumerate() {
        let range = ByteRange::new(GuestAddr::new(at + 4 * i as u64), 4).expect("range");
        mem.apply_commit(range, &w.to_be_bytes()).expect("mapped");
    }
    for (i, w) in sibling.words.iter().enumerate() {
        let range = ByteRange::new(GuestAddr::new(SIBLING_CODE + 4 * i as u64), 4).expect("range");
        mem.apply_commit(range, &w.to_be_bytes()).expect("mapped");
    }
    let mut gprs = Vec::new();
    for seed in r.seeds {
        match *seed {
            Seed::Ring(reg, base, bytes, shuffle) => {
                gprs.push((reg, build_ring(&mut mem, base, bytes, shuffle)));
            }
            Seed::Links(reg, lines) => {
                for (i, &line) in lines.iter().enumerate() {
                    write_u64(&mut mem, line + 8, lines[(i + 1) % lines.len()]);
                }
                gprs.push((reg, lines[0]));
            }
            _ => {}
        }
    }
    let exit = at + 4 * words.len() as u64;

    let counter = r.seeds.iter().find_map(|s| match s {
        Seed::Counter(k) => Some(*k),
        _ => None,
    });
    let mut rt = Runtime::new(mem, Budget::new(1), usize::MAX);
    // The replay reads clocks and registers, never the trace, so it
    // records no trace and hashes no instruction.
    rt.set_mode(RuntimeMode::FaultDriven);
    let seeds = r.seeds;
    let code: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    let unit = rt.register_unit_with(|id| {
        let mut ppu = PpuExecutionUnit::new(id);
        if shadowed {
            ppu.set_instruction_shadow(cellgov_ppu::shadow::PredecodedShadow::build(at, &code));
        }
        let state = ppu.state_mut();
        state.pc = at;
        match counter {
            Some(k) => state.set_gpr(k, warm + timed),
            None => state.set_ctr(warm + timed),
        }
        for seed in seeds {
            match *seed {
                Seed::Gpr(k, v) => state.set_gpr(k, v),
                Seed::Fpr(k, v) => state.set_fpr(k, v),
                Seed::Ring(..) | Seed::Links(..) | Seed::Counter(_) | Seed::Inhibited(..) => {}
            }
        }
        for &(k, v) in &gprs {
            state.set_gpr(k, v);
        }
        ppu
    });
    let sibling_ids: Vec<_> = (0..siblings)
        .map(|_| {
            rt.register_unit_with(|id| {
                let mut ppu = PpuExecutionUnit::new(id);
                let state = ppu.state_mut();
                state.pc = SIBLING_CODE;
                state.set_ctr(u64::MAX);
                for seed in sibling.seeds {
                    match *seed {
                        Seed::Gpr(k, v) => state.set_gpr(k, v),
                        Seed::Fpr(k, v) => state.set_fpr(k, v),
                        Seed::Ring(..)
                        | Seed::Links(..)
                        | Seed::Counter(_)
                        | Seed::Inhibited(..) => {}
                    }
                }
                ppu
            })
        })
        .collect();

    let state = |rt: &Runtime| -> cellgov_ppu::state::PpuState {
        rt.registry()
            .get(unit)
            .and_then(|u| u.as_any().downcast_ref::<PpuExecutionUnit>())
            .expect("the PPU unit")
            .state()
            .clone()
    };
    // The count the loop's head sees after the warming half runs.
    let left = |s: &cellgov_ppu::state::PpuState| match counter {
        Some(k) => s.gpr[k],
        None => s.ctr(),
    };
    // The first sibling's pc, and its clock and count of passes through
    // its loop's head so far.
    let sibling_pc = |rt: &Runtime| {
        sibling_ids.first().map(|&id| {
            rt.registry()
                .get(id)
                .and_then(|u| u.as_any().downcast_ref::<PpuExecutionUnit>())
                .expect("the sibling PPU unit")
                .state()
                .pc
        })
    };
    let mut sibling_rounds = 0u64;
    let mut sibling_was_at_head = false;
    let sibling_mark = |rt: &Runtime, rounds: u64| {
        sibling_ids
            .first()
            .map(|&id| (rt.registry().clock(id).raw(), rounds))
    };
    let mut halfway = None;
    // A sibling's instructions cost fewer cycles than most loops', so the
    // scheduler gives it several steps for each of the loop's. A loop
    // with an inner loop runs up to four times its words an iteration.
    let bound = 4 * ((warm + timed) * (words.len() as u64 + 1) + 16) * (16 * siblings as u64 + 1);
    for _ in 0..bound {
        let s = state(&rt);
        if s.pc == exit {
            break;
        }
        if let Some(pc) = sibling_pc(&rt) {
            let at_head = pc == SIBLING_CODE;
            if at_head && !sibling_was_at_head {
                sibling_rounds += 1;
            }
            sibling_was_at_head = at_head;
        }
        if halfway.is_none() && s.pc == at && left(&s) == timed {
            halfway = Some((
                rt.registry().clock(unit).raw(),
                sibling_mark(&rt, sibling_rounds),
            ));
        }
        if rt.registry().effective_status(unit) == Some(UnitStatus::Faulted) {
            return None;
        }
        let mut step = rt
            .step()
            .unwrap_or_else(|e| panic!("loop {} at pc {:#x}: {e:?}", r.loop_index, s.pc));
        rt.commit_step(&mut step).expect("the step commits");
    }
    assert_eq!(state(&rt).pc, exit, "loop {} ran to its exit", r.loop_index);
    for &s in &sibling_ids {
        assert_eq!(
            rt.registry().effective_status(s),
            Some(UnitStatus::Runnable),
            "the sibling ran beside loop {}",
            r.loop_index,
        );
    }
    let (halfway, sibling_half) = halfway.expect("the loop passed its halfway count");
    let sibling_cycles = match (sibling_half, sibling_mark(&rt, sibling_rounds)) {
        (Some((c0, n0)), Some((c1, n1))) if n1 > n0 => Some((c1 - c0) as f64 / (n1 - n0) as f64),
        _ => None,
    };
    Some(Measured {
        cycles: (rt.registry().clock(unit).raw() - halfway) as f64 / timed as f64,
        sibling_cycles,
        r3: state(&rt).gpr[3],
    })
}

/// Asserts that a check found no miss. Each entry of `misses` names one
/// row that missed, with its inputs.
fn assert_no_misses(checked: usize, misses: &[String]) {
    assert!(checked > 0, "the check has no rows");
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// Asserts that CellGov's cycles an iteration of each loop in `loops` lie
/// within `band` of the console's fastest run. `band` is a share of that
/// run.
pub(crate) fn assert_loops_within_band(
    loops: impl IntoIterator<Item = usize>,
    band: f64,
    cellgov: impl Fn(usize) -> f64,
    console: impl Fn(usize) -> f64,
) {
    let mut checked = 0;
    let mut misses = Vec::new();
    for k in loops {
        checked += 1;
        let (model, fastest) = (cellgov(k), console(k));
        // A NaN row compares false to the band, so it counts as a miss.
        let within = (model - fastest).abs() / fastest <= band;
        if !within {
            misses.push(format!(
                "loop {k}: CellGov {model:.2} cycles an iteration, the console's fastest \
                 {fastest:.2}"
            ));
        }
    }
    assert_no_misses(checked, &misses);
}

/// Asserts that CellGov's cycles an iteration of each case lie within
/// `band` of the console's cycles for the same case. `band` is a share of
/// the console's cycles.
pub(crate) fn assert_cases_within_band(cellgov: &[f64], console: &[f64], band: f64) {
    assert_eq!(
        cellgov.len(),
        console.len(),
        "one CellGov time for each case"
    );
    let misses: Vec<String> = cellgov
        .iter()
        .zip(console)
        .enumerate()
        // A NaN case compares false to the band, so it counts as a miss.
        .filter(|&(_, (model, run))| {
            let within = (model - run).abs() <= band * run;
            !within
        })
        .map(|(c, (model, run))| {
            format!("case {c}: CellGov {model:.2} cycles an iteration, the console {run:.2}")
        })
        .collect();
    assert_no_misses(console.len(), &misses);
}

#[cfg(test)]
mod band_check_tests {
    use super::{assert_cases_within_band, assert_loops_within_band};

    /// The panic message of `check`, or `None` when it does not panic.
    fn panic_message(check: impl FnOnce() + std::panic::UnwindSafe) -> Option<String> {
        let payload = std::panic::catch_unwind(check).err()?;
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
    }

    #[test]
    fn a_loop_whose_times_are_both_zero_is_a_miss_of_the_band() {
        let message = panic_message(|| assert_loops_within_band([3], 0.06, |_| 0.0, |_| 0.0));
        assert!(
            message.as_deref().is_some_and(|m| m.contains("loop 3")),
            "{message:?}"
        );
    }

    #[test]
    fn a_case_with_a_nan_console_time_is_a_miss_of_the_band() {
        let message =
            panic_message(|| assert_cases_within_band(&[1.0, 2.0], &[1.0, f64::NAN], 0.1));
        assert!(
            message.as_deref().is_some_and(|m| m.contains("case 1")),
            "{message:?}"
        );
    }
}

/// The side of the console's run that a known difference lies on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Side {
    Under,
    Over,
}

/// Asserts that CellGov's cycles an iteration of each loop in `rows` lie
/// outside `band` of the console's fastest run, on the side the row
/// names.
///
/// The check fails when the model comes within the band, or crosses to
/// the other side. Then move the loop into the held set.
pub(crate) fn assert_known_differences(
    rows: impl IntoIterator<Item = (usize, Side)>,
    band: f64,
    cellgov: impl Fn(usize) -> f64,
    console: impl Fn(usize) -> f64,
) {
    let mut checked = 0;
    for (k, side) in rows {
        checked += 1;
        let (model, fastest) = (cellgov(k), console(k));
        let lies = if model < (1.0 - band) * fastest {
            Some(Side::Under)
        } else if model > (1.0 + band) * fastest {
            Some(Side::Over)
        } else {
            None
        };
        assert_eq!(
            lies,
            Some(side),
            "loop {k}: CellGov {model:.2} cycles an iteration, the console's fastest \
             {fastest:.2}; when the model holds the loop, move it into the held set",
        );
    }
    assert!(checked > 0, "the check has no rows");
}

/// One loop of a spread check:
///
/// - the loop;
/// - CellGov's cycles an iteration;
/// - the console's fastest run;
/// - the console's spread over its runs;
/// - one timebase tick over the loop's console iterations, in cycles an
///   iteration.
pub(crate) type SpreadRow = (usize, f64, f64, f64, f64);

/// One timebase tick over `iterations`, in cycles an iteration.
pub(crate) fn tick_per(iterations: f64) -> f64 {
    PPU_CYCLES_PER_TB_TICK as f64 / iterations
}

/// The capture's resolution below a fastest run, in timebase ticks over
/// the loop's iterations.
///
/// Each run's `mftb` pair reads the timebase to one tick, and the timed
/// window holds the loop's entry and exit, which a steady-state replay
/// leaves out. In the captures this check replays, each loop the model
/// times below the fastest run lies less than 8 ticks below it, or 35
/// ticks or more below it.
const RESOLUTION_TICKS: f64 = 8.0;

/// The fastest run and the spread of the rounds that agree.
///
/// `rounds` holds each round's fastest run. The slowest round is disturbed
/// when it lies farther above the next slowest round than that round lies
/// above the fastest. The spread then reaches the next slowest round only.
///
/// # Panics
///
/// Panics when `rounds` has fewer than 3 entries.
pub(crate) fn agreeing(rounds: &[f64]) -> (f64, f64) {
    let mut sorted = rounds.to_vec();
    sorted.sort_by(f64::total_cmp);
    let [fastest, .., next, slowest] = sorted[..] else {
        panic!("agreeing rounds need at least 3 rounds: {rounds:?}");
    };
    let top = if slowest - next > next - fastest {
        next
    } else {
        slowest
    };
    (fastest, top - fastest)
}

#[cfg(test)]
mod agreeing_tests {
    use super::agreeing;

    #[test]
    fn the_spread_reaches_the_slowest_round_unless_it_is_disturbed() {
        // The fastest run is 10 in every row, and the rounds are given
        // out of order. A slowest round farther above the next slowest
        // than the next slowest lies above the fastest is disturbed, so
        // the spread then reaches the next slowest only.
        let rows: [(&[f64], (f64, f64)); 5] = [
            // The slowest lies as far above the next as the next above the
            // fastest: it agrees.
            (&[12.0, 10.0, 11.0], (10.0, 2.0)),
            (&[13.0, 10.0, 11.0], (10.0, 1.0)),
            // The middle rounds do not set the spread.
            (&[11.0, 20.0, 10.0, 10.5], (10.0, 1.0)),
            (&[11.5, 11.0, 10.0, 10.5], (10.0, 1.5)),
            (&[10.0, 10.0, 10.0], (10.0, 0.0)),
        ];
        for (rounds, expected) in rows {
            assert_eq!(agreeing(rounds), expected, "rounds {rounds:?}");
        }
    }

    #[test]
    #[should_panic(expected = "agreeing rounds need at least 3 rounds")]
    fn two_rounds_are_too_few_to_tell_a_disturbed_one() {
        agreeing(&[10.0, 11.0]);
    }
}

/// Whether `model` lies in the console's window: at most the capture's
/// resolution below its fastest run, and at most `spread` above it.
///
/// No console run is faster than the fastest run, so only the capture's
/// resolution supports a model below it.
pub(crate) fn within_spread(model: f64, fastest: f64, spread: f64, tick: f64) -> bool {
    model >= fastest - RESOLUTION_TICKS * tick && model <= fastest + spread
}

#[cfg(test)]
mod spread_window_tests {
    use super::{assert_within_spread_or_residual, within_spread};

    #[test]
    #[should_panic(expected = "no longer lies on the side")]
    fn a_residual_below_the_window_refuses_a_model_above_it() {
        // A fastest run of 50 cycles and a spread of 0.5; the residual
        // holds a model up to 2.5 cycles below the window, and the model
        // lies 2 cycles above the fastest run.
        assert_within_spread_or_residual(&[(0, 52.0, 50.0, 0.5, 0.01)], &[(0, -2.5)]);
    }

    #[test]
    #[should_panic(expected = "the residual of loop 1 names no row")]
    fn a_residual_of_a_loop_no_row_times_is_refused() {
        assert_within_spread_or_residual(&[(0, 50.0, 50.0, 0.5, 0.01)], &[(1, -2.5)]);
    }

    #[test]
    #[should_panic(expected = "no longer lies on the side")]
    fn a_residual_refuses_a_model_farther_below_the_window_than_its_bound() {
        // The model lies 3 cycles below the fastest run, and the residual
        // holds it 2.5.
        assert_within_spread_or_residual(&[(0, 47.0, 50.0, 0.5, 0.01)], &[(0, -2.5)]);
    }

    #[test]
    #[should_panic(expected = "now lands within the console's spread")]
    fn a_residual_of_a_loop_inside_the_window_is_refused() {
        assert_within_spread_or_residual(&[(0, 50.0, 50.0, 0.5, 0.01)], &[(0, -2.5)]);
    }

    #[test]
    #[should_panic(expected = "with a spread of")]
    fn a_loop_outside_the_window_with_no_residual_is_refused() {
        assert_within_spread_or_residual(&[(0, 47.0, 50.0, 0.5, 0.01)], &[]);
    }

    #[test]
    #[should_panic(expected = "the check has no rows")]
    fn a_check_with_no_rows_is_refused() {
        assert_within_spread_or_residual(&[], &[]);
    }

    #[test]
    fn a_residual_holds_a_model_on_its_side_of_the_window_within_its_bound() {
        // Loop 0 lies 2 cycles below the window and loop 1 lies 2 above it.
        assert_within_spread_or_residual(
            &[(0, 48.0, 50.0, 0.5, 0.01), (1, 52.0, 50.0, 0.5, 0.01)],
            &[(0, -2.5), (1, 2.5)],
        );
    }

    #[test]
    fn the_window_reaches_the_resolution_below_the_fastest_run_and_the_spread_above_it() {
        // A fastest run of 50 cycles, a spread of 20 and a resolution of
        // 8 ticks of 0.01 cycles.
        let cases = [
            (29.9, false),
            (49.9, false),
            (49.95, true),
            (50.0, true),
            (70.0, true),
            (70.1, false),
        ];
        for (model, within) in cases {
            assert_eq!(
                within_spread(model, 50.0, 20.0, 0.01),
                within,
                "model {model}"
            );
        }
    }
}

/// Asserts that each loop of `rows` lies within the console's window of
/// [`within_spread`], or lies outside it on the side its `residuals`
/// entry names. An entry's bound is the signed gap from the fastest run
/// that the model stays inside, in cycles an iteration: negative for a
/// model below the window, positive for one above it. So a bound sized
/// for a gap below the window fails a model that moves above it.
pub(crate) fn assert_within_spread_or_residual(rows: &[SpreadRow], residuals: &[(usize, f64)]) {
    assert_within_spread_or_residual_labelled(rows, residuals, |k| format!("loop {k}"));
}

/// [`assert_within_spread_or_residual`], with each loop named by `label`.
pub(crate) fn assert_within_spread_or_residual_labelled(
    rows: &[SpreadRow],
    residuals: &[(usize, f64)],
    label: impl Fn(usize) -> String,
) {
    assert!(!rows.is_empty(), "the check has no rows");
    for &(k, _) in residuals {
        assert!(
            rows.iter().any(|r| r.0 == k),
            "the residual of {} names no row: {rows:?}",
            label(k),
        );
    }
    for &(k, model, fastest, spread, tick) in rows {
        let name = label(k);
        let within = within_spread(model, fastest, spread, tick);
        match residuals.iter().find(|r| r.0 == k) {
            Some(&(_, bound)) => {
                assert!(
                    !within,
                    "{name} now lands within the console's spread; drop it from the \
                     residuals: {rows:?}",
                );
                let gap = model - fastest;
                assert!(
                    gap * bound > 0.0 && gap.abs() < bound.abs(),
                    "{name}: CellGov {model:.3} cycles an iteration, the console's fastest \
                     {fastest:.3}; the gap {gap:.3} no longer lies on the side of {bound} \
                     within it: {rows:?}",
                );
            }
            None => assert!(
                within,
                "{name}: CellGov {model:.3} cycles an iteration, the console's fastest \
                 {fastest:.3} with a spread of {spread:.3} and a tick of {tick:.5}: \
                 {rows:?}",
            ),
        }
    }
}

/// One named loop of a tolerance check: its name, CellGov's cycles an
/// iteration, and the console's fastest and slowest runs.
pub(crate) type ToleranceRow = (&'static str, f64, f64, f64);

/// Asserts that each loop of `rows` lies between the console's fastest
/// and slowest runs, or within `tolerance` of the fastest run as a share
/// of it.
///
/// A loop whose index has a `residuals` entry must lie outside both, and
/// less than the entry's bound in cycles from the fastest run.
pub(crate) fn assert_within_tolerance_or_residual(
    rows: &[ToleranceRow],
    tolerance: f64,
    residuals: &[(usize, f64)],
) {
    assert!(!rows.is_empty(), "the check has no rows");
    for (l, &(name, model, fastest, slowest)) in rows.iter().enumerate() {
        let apart = (model - fastest).abs();
        let within = (fastest..=slowest).contains(&model) || apart / fastest <= tolerance;
        match residuals.iter().find(|r| r.0 == l) {
            Some(&(_, bound)) => {
                assert!(
                    !within,
                    "{name} now lands within the console's tolerance; drop it from the \
                     residuals",
                );
                assert!(
                    apart < bound,
                    "{name}: CellGov {model:.2} cycles an iteration, the console's fastest \
                     {fastest:.2}, more than {bound} apart",
                );
            }
            None => assert!(
                within,
                "{name}: CellGov {model:.2} cycles an iteration, the console {fastest:.2} \
                 to {slowest:.2}",
            ),
        }
    }
}

/// Asserts that each loop of `rows` lies within `band` of the console's
/// fastest run, or on the side of it that its `residuals` entry names.
///
/// - `rows` holds the loop, CellGov's cycles an iteration and the
///   console's fastest run.
/// - A residual's bound is a signed share of the fastest run. Its sign
///   names the side, and the model must lie less than its size away.
pub(crate) fn assert_within_band_or_signed_residual(
    rows: &[(usize, f64, f64)],
    band: f64,
    residuals: &[(usize, f64)],
) {
    assert!(!rows.is_empty(), "the check has no rows");
    for &(k, model, fastest) in rows {
        let signed = (model - fastest) / fastest;
        let apart = signed.abs();
        match residuals.iter().find(|r| r.0 == k) {
            Some(&(_, bound)) => {
                assert!(
                    apart > band,
                    "loop {k} now lies within the band; drop it from the residuals: {rows:?}",
                );
                assert!(
                    signed * bound > 0.0 && apart < bound.abs(),
                    "loop {k}: CellGov {model:.2} cycles an iteration, the console's fastest \
                     {fastest:.2}, not on the side of it {bound} names or more than {bound} \
                     of it apart",
                );
            }
            None => assert!(
                apart <= band,
                "loop {k}: CellGov {model:.2} cycles an iteration, the console's fastest \
                 {fastest:.2}: {rows:?}",
            ),
        }
    }
}

/// One chain timed beside one sibling: the sibling, the chain, CellGov's
/// cycles an iteration, and the console's fastest, slowest and mean runs.
pub(crate) type ChainRow = (&'static str, &'static str, f64, f64, f64, f64);

/// Asserts that each chain of `rows` lies near the console beside its
/// sibling, or is a residual within its limit.
///
/// - A chain is near when it lies between the console's fastest and
///   slowest runs, or within `tolerance` of the mean as a share of it.
/// - `limit_of(sibling, chain)` gives a residual's limit: the share of the
///   mean it may lie from the mean. A residual must not lie near.
/// - `residuals` is the count of residuals that `rows` must time.
pub(crate) fn assert_chains_near_console(
    rows: &[ChainRow],
    tolerance: f64,
    residuals: usize,
    limit_of: impl Fn(&str, &str) -> Option<f64>,
) {
    assert!(!rows.is_empty(), "the check has no rows");
    let mut timed = 0;
    for &(sibling, chain, model, fastest, slowest, mean) in rows {
        let off = (model - mean).abs() / mean;
        let near = (fastest..=slowest).contains(&model) || off <= tolerance;
        if let Some(limit) = limit_of(sibling, chain) {
            timed += 1;
            assert!(
                !near,
                "{chain} beside {sibling} now lands near the console; drop it from the \
                 residuals: {rows:?}",
            );
            assert!(
                off <= limit,
                "{chain} beside {sibling}: CellGov {model:.2} cycles an iteration, the \
                 console's mean {mean:.2}: {rows:?}",
            );
        } else {
            assert!(
                near,
                "{chain} beside {sibling}: CellGov {model:.2} cycles an iteration, the \
                 console {fastest:.2} to {slowest:.2}, mean {mean:.2}: {rows:?}",
            );
        }
    }
    assert_eq!(timed, residuals, "every residual was timed");
}

#[test]
fn the_issue_model_times_each_table_loop_within_the_console_s_spread() {
    let w = table_words();
    let cycles = |k: usize, word: usize| {
        (w[word] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << TABLE_ITERATIONS_LOG2[k]) as f64
    };
    let mut rows = Vec::new();
    for r in &TABLE_REPLAYS {
        let cellgov = replay(r, 0)
            .unwrap_or_else(|| panic!("table loop {} faults in the interpreter", r.loop_index));
        let fastest = cycles(r.loop_index, 2 * r.loop_index);
        let spread = cycles(r.loop_index, 2 * r.loop_index + 1) - fastest;
        let tick = tick_per((1u64 << TABLE_ITERATIONS_LOG2[r.loop_index]) as f64);
        rows.push((r.loop_index, cellgov, fastest, spread, tick));
    }
    assert_eq!(rows.len(), 21, "every table loop replays");
    for &(k, _) in &TABLE_RESIDUALS {
        assert!(
            rows.iter().any(|r| r.0 == k),
            "the residual of table loop {k} names no row: {rows:?}",
        );
    }
    for &(k, cellgov, fastest, spread, tick) in &rows {
        let within = within_spread(cellgov, fastest, spread, tick);
        match TABLE_RESIDUALS.iter().find(|r| r.0 == k) {
            Some(&(_, below)) => {
                assert!(
                    !within,
                    "table loop {k} now lands within the console's spread; drop it \
                     from the residuals: {rows:?}",
                );
                let short = fastest - cellgov;
                assert!(
                    short > 0.0 && short < below,
                    "table loop {k}: CellGov {cellgov:.3} cycles an iteration, the \
                     console's fastest {fastest:.3}, more than {below} apart: {rows:?}",
                );
            }
            None => assert!(
                within,
                "table loop {k}: CellGov {cellgov:.3} cycles an iteration, the \
                 console's fastest {fastest:.3} with a spread of {spread:.3}: {rows:?}",
            ),
        }
    }
}

/// The `ppu_issue_table` loops the model times below the console's
/// window, each with the cycles an iteration it may fall short by.
///
/// - Loops 1 and 2: the dependent `mulli` and `mullw` loops take 65.76
///   and 90.83 cycles an iteration. Like the dependent `add` loop, each
///   multiply takes a fraction of a cycle more than its whole latency of
///   8 or 11, an accepted gap from the `ppu_issue_chain` capture
///   (`console_ppu_issue_chain.rs`).
/// - Loop 17: the `stmw` and `lmw` pair to one line takes 138.8. The
///   model's drain of the store queue's 16-byte entries gives 118, as it
///   does for the same loop of the `ppu_issue_multiple` capture
///   (`console_ppu_issue_multiple.rs`). The `stmw` waits for none of the
///   `lmw` targets it stores, as it waits for no `lwz` of its first
///   source in the `ppu_issue_store_data_wait` capture.
/// - The other loops: the whole-cycle latencies the model charges come to
///   0.07 to 8.5 percent less than the console's fastest run. This gap is
///   open work.
const TABLE_RESIDUALS: [(usize, f64); 18] = [
    (0, 0.5),
    (1, 2.0),
    (2, 3.0),
    (3, 4.0),
    (4, 8.0),
    (5, 28.0),
    (6, 17.0),
    (8, 2.0),
    (10, 0.5),
    (12, 0.5),
    (13, 1.0),
    (14, 2.0),
    (15, 2.0),
    (16, 2.0),
    (17, 21.0),
    (18, 2.0),
    (19, 1.0),
    (20, 0.5),
];

/// The loops the model times below the console's window, each with the
/// signed gap from the fastest run it stays inside, in cycles an
/// iteration.
///
/// - Loop 2: eight dependent `add`. The model's 16 cycles an iteration is
///   the add's latency eight times; the console's fastest run takes 16.28
///   and its slowest 16.41. The excess is an accepted gap from the
///   `ppu_issue_chain` capture, where the same loop's fastest run takes
///   16.51.
/// - The other loops: the whole-cycle latencies the model charges come to
///   0.1 to 3.5 percent less than the console's fastest run. This gap is
///   open work.
const RESIDUALS: [(usize, f64); 15] = [
    (0, -0.5),
    (1, -0.5),
    (2, -1.0),
    (3, -2.0),
    (4, -1.0),
    (5, -2.0),
    (6, -4.0),
    (7, -3.0),
    (8, -0.5),
    (9, -0.5),
    (10, -0.5),
    (11, -0.5),
    (12, -2.0),
    (16, -2.0),
    (17, -0.5),
];

#[test]
fn the_issue_model_times_each_loop_within_the_console_s_spread() {
    let w = console_words();
    let mut rows = Vec::new();
    for r in &REPLAYS {
        let Some(cellgov) = replay(r, 0) else {
            panic!("loop {} faults in the interpreter", r.loop_index);
        };
        let fastest = console_cycles(&w, r.loop_index);
        let spread = console_slowest(&w, r.loop_index) - fastest;
        let tick = loop_tick(r.loop_index);
        rows.push((r.loop_index, cellgov, fastest, spread, tick));
    }
    assert_eq!(rows.len(), 20, "every loop replays");
    assert_within_spread_or_residual(&rows, &RESIDUALS);
}

/// The loops the probe times beside its busy sibling, each with the loop
/// whose body it repeats.
const SIBLING_LOOPS: [(usize, usize); 3] = [(20, 1), (21, 2), (22, 11)];

/// The loops beside the busy sibling that the model times below the
/// console's window, each with the signed gap from the fastest run it
/// stays inside, in cycles an iteration. The whole-cycle latencies the
/// model charges come to 1.2 to 1.5 percent less than the console's
/// fastest run. This gap is open work.
const SIBLING_RESIDUALS: [(usize, f64); 3] = [(20, -0.5), (21, -0.5), (22, -1.0)];

/// The `REPLAYS` entry for loop `k`.
pub(crate) fn replay_of(k: usize) -> &'static Replay {
    REPLAYS
        .iter()
        .find(|r| r.loop_index == k)
        .expect("a replay of the loop")
}

#[test]
fn the_issue_model_times_each_loop_beside_a_busy_sibling_just_below_the_console_s_window() {
    let w = console_words();
    let mut rows = Vec::new();
    for (k, body) in SIBLING_LOOPS {
        let base = replay_of(body);
        let r = Replay {
            loop_index: k,
            words: base.words,
            seeds: base.seeds,
        };
        let cellgov = replay(&r, 1).expect("the loop replays");
        let fastest = console_cycles(&w, k);
        let spread = console_slowest(&w, k) - fastest;
        rows.push((k, cellgov, fastest, spread, loop_tick(k)));
    }
    assert_within_spread_or_residual(&rows, &SIBLING_RESIDUALS);
}

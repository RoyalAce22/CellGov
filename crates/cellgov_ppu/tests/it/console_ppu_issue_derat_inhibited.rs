//! The data ERAT costs that CellGov charges caching-inhibited accesses and
//! cancelled touches, against the `ppu_issue_derat_inhibited`,
//! `ppu_issue_derat_inhibited_pairs`, `ppu_issue_derat_cancelled_touch`
//! and `ppu_issue_derat_cancelled_mixed` console captures.
//!
//! Each loop of the four probes loads an L1-held line H, makes one to
//! three accesses to RSX local memory, which is caching-inhibited, loads H again
//! and runs a multiply chain. The M loops reach 4 KB blocks that the ERAT
//! does not hold, and the J loops reach blocks that it holds. Each row
//! below compares two loops, and gives the cycles CellGov charges the
//! first more than the second.

use cellgov_ps3_abi::hw::ppu_issue::{
    PPU_CACHE_OP_DERAT_MISS_CYCLES, PPU_CYCLES_PER_TB_TICK, PPU_TOUCH_DERAT_MISS_CYCLES,
};

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// The local memory address that libgcm gives a game process.
const LOCAL: u64 = 0xC000_0000;

/// The fastest run of each loop of `probe`, in core cycles an iteration.
/// The probe times `loops` loops and ends its payload with `done`.
fn console_cycles(probe: &str, loops: usize, done: u64) -> Vec<f64> {
    let path = cellgov_micro_suite::required_capture!(probe, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * loops + 6), "{probe}");
    let words: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    let tail = &words[2 * loops..];
    assert_eq!(
        tail,
        [0, LOCAL, 0, 9, u64::from(ITERATIONS_LOG2), done],
        "{probe}: rsxInit, local memory, alignment, runs, iterations and the done word"
    );
    (0..loops)
        .map(|k| (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64)
        .collect()
}

/// The most cycles an iteration by which the console's difference of two
/// loops may lie from CellGov's charge.
const GAP: f64 = 4.0;

/// The most cycles an iteration by which the console's difference of two
/// loops that each load from local memory may lie from CellGov's charge.
/// Such a load takes about 1000 cycles, and its time moves by tens of
/// cycles with its address.
const LOAD_GAP: f64 = 6.0;

/// The most cycles an iteration by which the console's difference of two
/// loops with three cancelled touches each may lie from CellGov's charge.
/// A cancelled touch that misses costs the console 30 cycles and CellGov
/// [`PPU_TOUCH_DERAT_MISS_CYCLES`].
const THREE_TOUCH_GAP: f64 = 6.0;

/// One case: its name, the capture's loop times, the loop, the loop it
/// compares with, CellGov's charge and the gap allowed.
type Row<'a> = (&'a str, &'a [f64], usize, usize, f64, f64);

#[test]
fn each_inhibited_access_waits_for_the_erat_as_the_console_does() {
    let single = console_cycles("ppu_issue_derat_inhibited", 12, 0x5050_4349);
    let pairs = console_cycles("ppu_issue_derat_inhibited_pairs", 14, 0x5050_4950);
    let touches = console_cycles("ppu_issue_derat_cancelled_touch", 10, 0x5050_4354);
    // Loops 1 to 4 of this probe compare with one another, since its
    // first loop ran in a warm-up tail.
    let mixed = console_cycles("ppu_issue_derat_cancelled_mixed", 6, 0x5050_434D);
    let (block, touch) = (
        PPU_CACHE_OP_DERAT_MISS_CYCLES as f64,
        PPU_TOUCH_DERAT_MISS_CYCLES as f64,
    );
    // Rows are sorted by name.
    let rows: [Row; 17] = [
        (
            "a cancelled touch after a store, held",
            &pairs,
            8,
            0,
            0.0,
            GAP,
        ),
        (
            "a cancelled touch after a store, missed",
            &pairs,
            7,
            0,
            block,
            GAP,
        ),
        (
            "a cancelled touch after a store that followed a cancelled touch, held",
            &mixed,
            2,
            4,
            0.0,
            GAP,
        ),
        (
            "a cancelled touch after a store that followed a cancelled touch, missed",
            &mixed,
            1,
            3,
            0.0,
            GAP,
        ),
        ("a cancelled touch, held", &pairs, 6, 0, touch, GAP),
        ("a cancelled touch, missed", &pairs, 5, 0, touch, GAP),
        ("a load", &single, 1, 2, block, LOAD_GAP),
        ("a store", &pairs, 1, 2, block, GAP),
        (
            "a store after a cancelled touch, held",
            &pairs,
            10,
            0,
            0.0,
            GAP,
        ),
        (
            "a store after a cancelled touch, missed",
            &pairs,
            9,
            0,
            touch,
            GAP,
        ),
        (
            "a store and two cancelled touches, held",
            &touches,
            6,
            0,
            0.0,
            GAP,
        ),
        (
            "a store and two cancelled touches, missed",
            &touches,
            5,
            0,
            block,
            GAP,
        ),
        (
            "a store, then a store to its block",
            &pairs,
            3,
            4,
            block,
            GAP,
        ),
        (
            "three cancelled touches, held",
            &touches,
            4,
            0,
            3.0 * touch,
            THREE_TOUCH_GAP,
        ),
        (
            "three cancelled touches, missed",
            &touches,
            3,
            0,
            3.0 * touch,
            THREE_TOUCH_GAP,
        ),
        (
            "two cancelled touches, held",
            &touches,
            2,
            0,
            2.0 * touch,
            GAP,
        ),
        (
            "two cancelled touches, missed",
            &touches,
            1,
            0,
            2.0 * touch,
            GAP,
        ),
    ];
    for (name, cycles, k, base, charge, gap) in rows {
        let console = cycles[k] - cycles[base];
        assert!(
            (console - charge).abs() <= gap,
            "{name}: loops {k} and {base}: the console adds {console:.2} cycles, CellGov \
             {charge}, more than {gap} apart",
        );
    }
}

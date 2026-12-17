//! A store that misses the data ERAT completes, for a younger `mfvscr`,
//! no earlier than the ERAT holds its translation. The
//! `ppu_issue_derat_store_drain` capture holds the cycles that the translation
//! adds after an `std` and after an `stfd`.

use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// Line 0 of a 4 KB block that a fresh model's ERAT and caches do not
/// hold.
const BLOCK: u64 = 0x100_0000;

/// `dcbt r0, r11`: a touch of line 0 of [`BLOCK`], which puts the block
/// in the ERAT and writes no register.
const WARM: I = I::Dcbt {
    ra: 0,
    rb: 11,
    th: 0,
};
/// The offset of line 17 of [`BLOCK`], which the touch does not bring.
const LINE_17: i16 = 17 * k::PPU_CACHE_LINE_BYTES as i16;

/// The cycles from the issue of `store` to the issue of an `mfvscr` after
/// it, with [`WARM`] before the store when `warmed`.
fn drain_wait(store: I, warmed: bool) -> u64 {
    let mut timing = PpeTiming::new();
    let mut state = PpuState::new();
    state.set_gpr(11, BLOCK);
    let before: &[I] = if warmed { &[WARM] } else { &[] };
    let program: Vec<I> = (before.iter().copied())
        .chain([store, I::Mfvscr { vt: 3 }])
        .collect();
    let mut cycles = Vec::new();
    for (i, insn) in program.iter().enumerate() {
        let at = 0x1000 + 4 * i as u64;
        let (ops, n) = classify(insn, &state);
        let issued = timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        cycles.push(issued[0]);
    }
    let n = cycles.len();
    cycles[n - 1] - cycles[n - 2]
}

#[test]
fn an_mfvscr_after_a_store_that_misses_the_erat_also_waits_for_the_erat() {
    // Each row: its name, the store, and the cycles that the miss adds to
    // the wait. The data path of an `stfd` outlasts the translation. The
    // miss adds only the cycles of the translation that the path does not
    // cover.
    let rows = [
        (
            "std",
            I::Std {
                rs: 4,
                ra: 11,
                imm: LINE_17,
            },
            k::PPU_DERAT_MISS_CYCLES,
        ),
        (
            "stfd",
            I::Stfd {
                frs: 1,
                ra: 11,
                imm: LINE_17,
            },
            k::PPU_DERAT_MISS_CYCLES + k::PPU_MFVSCR_STORE_WAIT_CYCLES
                - k::PPU_MFVSCR_FP_STORE_WAIT_CYCLES,
        ),
    ];
    for (name, store, added) in rows {
        assert_eq!(
            drain_wait(store, false),
            drain_wait(store, true) + added,
            "{name}",
        );
    }
}

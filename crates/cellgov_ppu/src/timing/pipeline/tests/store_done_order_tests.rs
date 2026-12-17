//! The cycle at which a store completes, for a younger `mfvscr`, after an
//! older store. The `ppu_issue_mfvscr_stores` capture holds the cycles that a
//! second store adds, and the docs of [`k::PPU_MFVSCR_QUEUED_STORE_CYCLES`] and
//! [`k::PPU_MFVSCR_STORE_GAP_CYCLES`] describe them.

use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// Line 0 of a 4 KB block that a fresh model's ERAT and caches do not
/// hold.
const BLOCK: u64 = 0x100_0000;

/// `dcbt r0, r11`: a touch of line 0 of [`BLOCK`], which puts the block
/// in the ERAT, so no store's translation waits.
const WARM: I = I::Dcbt {
    ra: 0,
    rb: 11,
    th: 0,
};
/// The offset of line 17 of [`BLOCK`], which the touch does not bring.
const LINE_17: i16 = 17 * k::PPU_CACHE_LINE_BYTES as i16;

/// `std r4, offset(r11)`.
const fn std(offset: i16) -> I {
    I::Std {
        rs: 4,
        ra: 11,
        imm: offset,
    }
}

/// The issue cycle of each instruction of `program`.
fn issues(program: &[I]) -> Vec<u64> {
    let mut timing = PpeTiming::new();
    let mut state = PpuState::new();
    state.set_gpr(11, BLOCK);
    let mut cycles = Vec::new();
    for (i, insn) in program.iter().enumerate() {
        let at = 0x1000 + 4 * i as u64;
        let (ops, n) = classify(insn, &state);
        let issued = timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        cycles.push(issued[0]);
    }
    cycles
}

/// The cycles from the issue of the last store of `stores` to the issue of
/// an `mfvscr` after it, with [`WARM`] before the stores.
fn drain_wait(stores: &[I]) -> u64 {
    let program: Vec<I> = [WARM]
        .into_iter()
        .chain(stores.iter().copied())
        .chain([I::Mfvscr { vt: 3 }])
        .collect();
    let cycles = issues(&program);
    let n = cycles.len();
    cycles[n - 1] - cycles[n - 2]
}

#[test]
fn an_mfvscr_waits_longer_for_a_store_that_issues_before_an_older_store_completes() {
    let rows = [
        ("an older store to another doubleword", std(LINE_17 + 8), {
            k::PPU_MFVSCR_QUEUED_STORE_CYCLES
        }),
        (
            "an older store to the same doubleword",
            std(LINE_17),
            k::PPU_MFVSCR_QUEUED_STORE_CYCLES + k::PPU_MFVSCR_SAME_DOUBLEWORD_CYCLES,
        ),
    ];
    let alone = drain_wait(&[std(LINE_17)]);
    for (name, older, added) in rows {
        assert_eq!(drain_wait(&[older, std(LINE_17)]), alone + added, "{name}");
    }
}

#[test]
fn an_mfvscr_after_a_quick_store_waits_for_the_slow_store_before_it_and_one_cycle_more() {
    let slow = I::Stfd {
        frs: 1,
        ra: 11,
        imm: LINE_17,
    };
    let cycles = issues(&[WARM, slow, std(LINE_17 + 8), I::Mfvscr { vt: 3 }]);
    assert_eq!(
        cycles[3] - cycles[1],
        k::PPU_MFVSCR_FP_STORE_WAIT_CYCLES + k::PPU_MFVSCR_STORE_GAP_CYCLES,
        "stores complete in order, a cycle apart"
    );
}

//! A caching-inhibited load or store waits for the data ERAT when the
//! ERAT does not hold its 4 KB block, and holds the instructions after it.
//! So does a touch that a caching-inhibited page cancels, and a touch that
//! a fault cancels does not.
//!
//! The `ppu_issue_derat_inhibited` and `ppu_issue_derat_inhibited_pairs`
//! captures give the costs, which [`k::PPU_CACHE_OP_DERAT_MISS_CYCLES`]
//! and [`k::PPU_CANCELLED_TOUCH_DERAT_MISS_CYCLES`] describe.

use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The address that every access reaches.
const LINE: u64 = 0x100_0000;

const STW: I = I::Stw {
    rs: 10,
    ra: 11,
    imm: 0,
};
const LWZ: I = I::Lwz {
    rt: 3,
    ra: 11,
    imm: 0,
};
/// `addi r5,r4,1`, which reads no register the access writes.
const ADDI: I = I::Addi {
    rt: 5,
    ra: 4,
    imm: 1,
};

/// The cycles from `access` to the `addi` after it. A caching-inhibited
/// page holds `access`, or with `fault` a fault cancels its touch. The
/// ERAT holds the block of [`LINE`] first when `warm` is true.
fn gap(access: I, warm: bool, fault: bool) -> u64 {
    let mut timing = PpeTiming::new();
    if warm {
        timing.tables.caches.warm_translation(LINE);
    }
    let mut state = PpuState::new();
    state.set_gpr(11, LINE);
    let mut cycles = Vec::new();
    for (i, insn) in [access, ADDI].iter().enumerate() {
        let at = 0x1000 + 4 * i as u64;
        let (mut ops, n) = classify(insn, &state);
        for op in &mut ops[..n] {
            if fault {
                op.cancel_touch(false);
            } else {
                op.mark_inhibited(|_, _| true);
            }
        }
        let issued = timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        cycles.push(issued[0]);
    }
    cycles[1] - cycles[0]
}

#[test]
fn a_caching_inhibited_access_holds_the_next_instruction_for_an_erat_miss() {
    for (name, access, miss) in [
        ("lwz", LWZ, k::PPU_DERAT_MISS_CYCLES),
        ("stw", STW, k::PPU_CACHE_OP_DERAT_MISS_CYCLES),
    ] {
        assert_eq!(gap(access, false, false), miss, "{name}, cold");
        assert!(gap(access, true, false) <= 1, "{name}, warm");
    }
}

#[test]
fn only_a_touch_that_a_caching_inhibited_page_cancels_waits_for_the_erat() {
    const DCBT: I = I::Dcbt {
        ra: 0,
        rb: 11,
        th: 0,
    };
    assert_eq!(
        gap(DCBT, false, false),
        k::PPU_CANCELLED_TOUCH_DERAT_MISS_CYCLES,
        "a caching-inhibited page"
    );
    assert!(gap(DCBT, false, true) <= 1, "a fault");
}

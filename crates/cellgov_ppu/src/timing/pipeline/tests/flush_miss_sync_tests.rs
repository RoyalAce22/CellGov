//! A `sync` after a `dcbf` of a line the L2 does not hold.
//!
//! The `ppu_issue_page_cross_alias` capture shows that such a `dcbf`
//! delays the `sync` after it, and that a `dcbf` of a line the L2 holds
//! does not.

use super::super::pressure::stretch_pending;
use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The line each `dcbf` and `stw` reaches. A fresh model's L2 does not
/// hold it.
const LINE: u64 = 0x100_0000;

const DCBF: I = I::Dcbf {
    ra: 0,
    rb: 11,
    l: 0,
};
const STW: I = I::Stw {
    rs: 10,
    ra: 11,
    imm: 0,
};
const SYNC: I = I::Sync { l: 0 };
const ADDI: I = I::Addi {
    rt: 3,
    ra: 4,
    imm: 1,
};

/// Retires `insns` once as straight-line code into `timing`, and returns
/// the issue cycle of each op.
fn retire(timing: &mut PpeTiming, insns: &[I]) -> Vec<u64> {
    let mut state = PpuState::new();
    state.set_gpr(11, LINE);
    let mut cycles = Vec::new();
    for (i, insn) in insns.iter().enumerate() {
        let at = 0x1000 + 4 * i as u64;
        let (ops, n) = classify(insn, &state);
        let issued = timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        cycles.extend_from_slice(&issued[..n]);
    }
    cycles
}

#[test]
fn a_sync_after_a_dcbf_waits_for_the_flush_only_when_the_l2_did_not_hold_the_line() {
    // Each row: the loop, the index of its `dcbf`, and the cycles from
    // that `dcbf` before the last `sync` can start its hold.
    let rows = [
        (vec![DCBF, SYNC, ADDI], 0, k::PPU_DCBF_MISS_SYNC_CYCLES),
        (vec![STW, SYNC, DCBF, SYNC, ADDI], 2, 0),
    ];
    for (insns, dcbf, wait) in rows {
        let n = insns.len();
        let cycles = retire(&mut PpeTiming::new(), &insns);
        assert_eq!(cycles.len(), n);
        let start = cycles[n - 2].max(cycles[dcbf] + wait);
        assert_eq!(
            cycles[n - 1],
            start + k::PPU_SYNC_CYCLES,
            "the sync after the dcbf at index {dcbf} of {n} instructions",
        );
    }
}

#[test]
fn a_siblings_stall_delays_the_cycle_a_dcbf_miss_lets_a_sync_start() {
    let mut timing = PpeTiming::new();
    let cycles = retire(&mut timing, &[DCBF]);
    let flushed = cycles[0] + k::PPU_DCBF_MISS_SYNC_CYCLES;
    assert_eq!(timing.tables.flushed, flushed);
    stretch_pending(&mut timing.core, &mut timing.tables, cycles[0], 100);
    assert_eq!(timing.tables.flushed, flushed + 100);
}

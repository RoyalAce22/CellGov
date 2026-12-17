//! A `sync` after a `dcbf` of a line the L2 does not hold.
//!
//! The `ppu_issue_page_cross_alias` capture shows that such a `dcbf`
//! delays the `sync` after it, and that a `dcbf` of a line the L2 holds
//! does not. The `ppu_issue_store_hit_machines` capture shows that the
//! seventh such `dcbf` waits for one of the six read-and-claim machines.

use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The line each `dcbf` and `stw` reaches. A fresh model's L2 does not
/// hold it.
const LINE: u64 = 0x100_0000;

/// The first of the registers that hold the offset of line `i` from
/// [`LINE`].
const OFFSETS: u8 = 12;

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

/// A `dcbf` of each of the first `lines` lines from [`LINE`], a `sync`
/// and an `addi`.
fn flush_lines(lines: u8) -> Vec<I> {
    let flushes = (0..lines).map(|i| I::Dcbf {
        ra: 11,
        rb: OFFSETS + i,
        l: 0,
    });
    flushes.chain([SYNC, ADDI]).collect()
}

/// Retires `insns` once as straight-line code into `timing`, and returns
/// the issue cycle of each op.
fn retire(timing: &mut PpeTiming, insns: &[I]) -> Vec<u64> {
    let mut state = PpuState::new();
    state.set_gpr(11, LINE);
    for i in 0..8u8 {
        state.set_gpr(
            usize::from(OFFSETS + i),
            u64::from(i) * k::PPU_CACHE_LINE_BYTES,
        );
    }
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
    // that `dcbf` before the last `sync` can start its hold. The seventh
    // `dcbf` of seven lines waits for the first one's machine.
    let wait = k::PPU_DCBF_MISS_SYNC_CYCLES;
    let rows = [
        (vec![DCBF, SYNC, ADDI], 0, wait),
        (vec![STW, SYNC, DCBF, SYNC, ADDI], 2, 0),
        (flush_lines(6), 5, wait),
        (flush_lines(7), 0, 2 * wait),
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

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
const LWSYNC: I = I::Sync { l: 1 };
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
/// the issue cycle of each op. The data ERAT holds the block of [`LINE`]
/// first, so no `dcbf` waits for it.
fn retire(timing: &mut PpeTiming, insns: &[I]) -> Vec<u64> {
    timing.tables.caches.warm_translation(LINE);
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
    // Each row: the loop, the index of its first `dcbf`, and the cycles
    // from that `dcbf` before the last `sync` can start its hold. Each
    // later request leaves the L2 store queue one interval after the one
    // before it. The seventh `dcbf` of seven lines waits for the first
    // one's machine, and finds every machine busy, which adds a wait.
    let (wait, request) = (k::PPU_DCBF_MISS_SYNC_CYCLES, k::PPU_L2_REQUEST_CYCLES);
    let rows = [
        (vec![DCBF, SYNC, ADDI], 0, wait),
        (vec![STW, SYNC, DCBF, SYNC, ADDI], 2, 0),
        (flush_lines(6), 0, 5 * request + wait),
        (
            flush_lines(7),
            0,
            2 * wait + k::PPU_DCBF_MISS_RC_FULL_CYCLES,
        ),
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
fn an_lwsync_after_a_dcbf_holds_from_the_cycle_the_flush_request_leaves_the_store_queue() {
    // Each row: the loop, and the index of the `dcbf` whose request is
    // queued, if the L2 did not hold its line. The `lwsync` is second from
    // last, and an `addi` follows it.
    let spaced = |gap: usize| {
        [DCBF]
            .into_iter()
            .chain(std::iter::repeat_n(ADDI, gap))
            .chain([LWSYNC, ADDI])
            .collect::<Vec<_>>()
    };
    let queue = k::PPU_DCBF_MISS_QUEUE_CYCLES as usize;
    let rows = [
        (vec![LWSYNC, ADDI], None),
        (vec![DCBF, LWSYNC, ADDI], Some(0)),
        (spaced(4), Some(0)),
        // Two `addi` can issue in one cycle: this gap outlasts the request.
        (spaced(4 * queue), Some(0)),
        (vec![STW, SYNC, DCBF, LWSYNC, ADDI], None),
    ];
    for (insns, queued) in rows {
        let n = insns.len();
        let cycles = retire(&mut PpeTiming::new(), &insns);
        assert_eq!(cycles.len(), n);
        let leaves = queued.map_or(0, |i| cycles[i] + k::PPU_DCBF_MISS_QUEUE_CYCLES);
        assert_eq!(
            cycles[n - 1],
            cycles[n - 2].max(leaves) + k::PPU_LWSYNC_CYCLES,
            "the lwsync at index {} of {n} instructions",
            n - 2,
        );
    }
}

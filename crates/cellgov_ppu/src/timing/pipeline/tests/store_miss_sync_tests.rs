//! A barrier after a store to a line the L2 does not hold.
//!
//! [CBE-Handbook p:795 s:C.3.5] a `sync` or an `lwsync` at the bottom of the store queue waits for the L2's `sync_done` signal.
//!
//! The `ppu_issue_store_miss_barriers` capture shows that a store miss
//! adds the line's trip from memory to a `sync` after the store, and
//! nothing to an `lwsync` or an `isync`.

use super::super::pressure::stretch_pending;
use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The line every store writes. A fresh model's L2 does not hold it.
const LINE: u64 = 0x100_0000;
/// The line after [`LINE`].
const NEXT_LINE: u64 = LINE + k::PPU_CACHE_LINE_BYTES;
/// The bytes between two lines in one L2 congruence class.
const L2_SET_STRIDE: u64 = k::PPU_L2_SETS as u64 * k::PPU_CACHE_LINE_BYTES;

const STW: I = I::Stw {
    rs: 10,
    ra: 11,
    imm: 0,
};
/// A store to the line one L2 set stride after [`LINE`], in its
/// congruence class.
const STW_SAME_CLASS: I = I::Stw {
    rs: 10,
    ra: 12,
    imm: 0,
};
/// A store to the line after [`LINE`], in the next congruence class.
const STW_NEXT_CLASS: I = I::Stw {
    rs: 10,
    ra: 13,
    imm: 0,
};
/// A store to the line one L2 set stride after the line of
/// [`STW_NEXT_CLASS`], in its congruence class.
const STW_NEXT_SAME_CLASS: I = I::Stw {
    rs: 10,
    ra: 14,
    imm: 0,
};
const SYNC: I = I::Sync { l: 0 };
const LWSYNC: I = I::Sync { l: 1 };
const ADDI: I = I::Addi {
    rt: 3,
    ra: 4,
    imm: 1,
};

fn state() -> PpuState {
    let mut state = PpuState::new();
    state.set_gpr(11, LINE);
    state.set_gpr(12, LINE + L2_SET_STRIDE);
    state.set_gpr(13, NEXT_LINE);
    state.set_gpr(14, NEXT_LINE + L2_SET_STRIDE);
    state
}

/// Retires `insns` once as straight-line code into `timing`, and returns
/// the issue cycle of each op. The data ERAT holds the 4 KB blocks of
/// every stored line first, so no store waits for a translation.
fn retire(timing: &mut PpeTiming, insns: &[I]) -> Vec<u64> {
    for ea in [
        LINE,
        LINE + L2_SET_STRIDE,
        NEXT_LINE,
        NEXT_LINE + L2_SET_STRIDE,
    ] {
        timing.caches_mut().touch_translation(ea, Some(ea));
    }
    let state = state();
    let mut cycles = Vec::new();
    for (i, insn) in insns.iter().enumerate() {
        let at = 0x1000 + 4 * i as u64;
        let (ops, n) = classify(insn, &state);
        let issued = timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        cycles.extend_from_slice(&issued[..n]);
    }
    cycles
}

fn issued(insns: &[I]) -> Vec<u64> {
    retire(&mut PpeTiming::new(), insns)
}

/// `n` stores, each to the next line after [`LINE`].
fn store_misses(n: usize) -> Vec<I> {
    (0..n)
        .map(|i| I::Stw {
            rs: 10,
            ra: 11,
            imm: (i as i16) * k::PPU_CACHE_LINE_BYTES as i16,
        })
        .collect()
}

/// [CBE-Handbook p:143 s:6.1.5.6] the L2 has six read-and-claim state machines, and two of them never work on one congruence class at once.
#[test]
fn a_sync_after_store_misses_holds_until_six_machines_have_fetched_every_line() {
    assert_eq!(k::PPU_L2_RC_MACHINES, 6);
    // Each row:
    // - the stores before the sync;
    // - the requests that leave the L2 store queue before the request
    //   whose fetch starts the chain that completes last;
    // - the fetches in that chain;
    // - the fetches of the chain that found every machine busy behind the
    //   fetch of another store;
    // - the times the L2 store queue held the chain behind a store that
    //   waited for a machine on its congruence class.
    let rows = [
        (store_misses(1), 0, 1, 0, 0),
        (vec![STW, STW_SAME_CLASS], 0, 2, 0, 0),
        (vec![STW, STW_SAME_CLASS, STW_NEXT_CLASS], 0, 2, 0, 1),
        (
            vec![STW, STW_SAME_CLASS, STW_NEXT_CLASS, STW_NEXT_SAME_CLASS],
            0,
            3,
            0,
            1,
        ),
        (store_misses(6), 5, 1, 0, 0),
        (store_misses(7), 0, 2, 1, 0),
        (store_misses(12), 5, 2, 1, 0),
        (store_misses(13), 0, 3, 2, 0),
    ];
    for (mut insns, requests, fetches, full, holds) in rows {
        let n = insns.len();
        insns.extend([SYNC, ADDI]);
        let cycles = issued(&insns);
        assert_eq!(cycles.len(), n + 2);
        assert_eq!(
            cycles[n + 1],
            cycles[0]
                + requests * k::PPU_L2_MISS_REQUEST_CYCLES
                + fetches * k::PPU_STORE_MISS_FETCH_CYCLES
                + full * k::PPU_STORE_MISS_RC_FULL_STORE_CYCLES
                + holds * k::PPU_L2_CLASS_HOLD_CYCLES
                + k::PPU_SYNC_CYCLES
                + k::PPU_SYNC_STORE_CYCLES,
            "{n} store misses before the sync",
        );
    }
}

#[test]
fn an_lwsync_after_a_store_miss_does_not_wait_for_the_line() {
    let cycles = issued(&[STW, LWSYNC, ADDI]);
    assert_eq!(cycles.len(), 3);
    assert!(
        cycles[2] < cycles[0] + k::PPU_STORE_MISS_FETCH_CYCLES,
        "the instruction after the lwsync issues {} cycles after the store",
        cycles[2] - cycles[0],
    );
}

#[test]
fn an_isync_after_a_store_miss_does_not_wait_for_the_line() {
    let cycles = issued(&[STW, I::Isync, ADDI]);
    assert_eq!(cycles.len(), 3);
    assert!(
        cycles[2] < cycles[0] + k::PPU_STORE_MISS_FETCH_CYCLES,
        "the instruction after the isync issues {} cycles after the store",
        cycles[2] - cycles[0],
    );
}

#[test]
fn a_sync_after_stores_to_lines_the_l2_holds_waits_for_their_requests_and_no_fetch() {
    // Each row: the stores to lines the L2 holds before the sync. A
    // first run of the same stores and a sync brings each line in.
    for n in [1, 6] {
        let mut insns = store_misses(n);
        insns.push(SYNC);
        insns.extend(store_misses(n));
        insns.extend([SYNC, ADDI]);
        let cycles = issued(&insns);
        assert_eq!(cycles.len(), 2 * n + 3);
        let (first, sync) = (n + 1, 2 * n + 1);
        let last_request = cycles[first] + (n as u64 - 1) * k::PPU_L2_REQUEST_CYCLES;
        assert_eq!(
            cycles[sync + 1],
            cycles[sync].max(last_request) + k::PPU_SYNC_CYCLES + k::PPU_SYNC_STORE_CYCLES,
            "{n} stores to lines the L2 holds before the sync",
        );
    }
}

#[test]
fn a_microcoded_store_miss_has_its_line_fetch_cycles_after_its_last_issue_cycle() {
    let stmw = I::Stmw {
        rs: 24,
        ra: 11,
        imm: 0,
    };
    let (ops, n) = classify(&stmw, &state());
    assert_eq!(n, 1);
    let span = u64::from(ops[0].span);
    assert!(span > 2, "the stmw issues over {span} cycles");
    let mut timing = PpeTiming::new();
    let cycles = retire(&mut timing, &[stmw]);
    assert_eq!(cycles.len(), 1);
    assert_eq!(
        timing.tables.rc_done(),
        cycles[0] + span - 1 + k::PPU_STORE_MISS_FETCH_CYCLES
    );
}

#[test]
fn a_siblings_stall_delays_the_cycle_the_l2_has_a_store_missed_line() {
    let mut timing = PpeTiming::new();
    let cycles = retire(&mut timing, &[STW]);
    let fetched = cycles[0] + k::PPU_STORE_MISS_FETCH_CYCLES;
    assert_eq!(timing.tables.rc_done(), fetched);
    stretch_pending(&mut timing.core, &mut timing.tables, cycles[0], 100);
    assert_eq!(timing.tables.rc_done(), fetched + 100);
}

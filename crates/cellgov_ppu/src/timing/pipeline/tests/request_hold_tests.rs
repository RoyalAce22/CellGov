//! A thread whose stores and flushes find every read-and-claim machine
//! busy waits for one.
//!
//! [CBE-Handbook p:143 s:6.1.5.6] the L2 has six read-and-claim state machines, and two of them never work on one congruence class at once.
//! [CBE-Handbook p:144 s:6.1.5.7] the L2 store queue unloads first in, first out.

use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The first of the six lines each round flushes and stores to. A fresh
/// model's L2 does not hold it.
const LINE: u64 = 0x100_0000;

/// The rounds the thread retires.
const ROUNDS: usize = 16;

/// One round of the `ppu_issue_shared_kinds` capture's phase 5 sibling,
/// with no `bdnz`: a `dcbf` of each of six lines, then a `stw` to each.
/// No `sync` follows.
fn round() -> Vec<I> {
    let lines = 0..6u8;
    let flushes = lines.clone().map(|i| I::Dcbf {
        ra: 11,
        rb: 12 + i,
        l: 0,
    });
    let stores = lines.map(|i| I::Stw {
        rs: 10,
        ra: 11,
        imm: i16::from(i) * k::PPU_CACHE_LINE_BYTES as i16,
    });
    flushes.chain(stores).collect()
}

#[test]
fn a_thread_that_flushes_and_stores_with_no_sync_keeps_its_tasks_within_a_round_of_requests_and_a_task_of_its_clock(
) {
    let mut state = PpuState::new();
    state.set_gpr(11, LINE);
    for i in 0..6u8 {
        state.set_gpr(usize::from(12 + i), u64::from(i) * k::PPU_CACHE_LINE_BYTES);
    }
    let mut timing = PpeTiming::new();
    let insns = round();
    // The thread's next request leaves the L2 store queue no later than
    // the requests of one round after its clock, and its task takes at
    // most the longest task.
    let requests = 6 * (k::PPU_L2_REQUEST_CYCLES + k::PPU_L2_MISS_REQUEST_CYCLES);
    let bound = requests + super::super::LONGEST_RC_TASK;
    let mut peak = 0u64;
    for r in 0..ROUNDS {
        for (i, insn) in insns.iter().enumerate() {
            let at = 0x1000 + 4 * i as u64;
            let (ops, n) = classify(insn, &state);
            timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        }
        let ahead = timing.tables.rc_done().saturating_sub(timing.now());
        peak = peak.max(ahead);
        assert!(
            ahead <= bound,
            "round {r}: the machines' last task completes {ahead} cycles past the thread's clock"
        );
    }
    assert!(
        peak > 0,
        "the machines' tasks never lasted past the thread's clock"
    );
}

/// [CBE-Handbook p:147 s:6.1.6.4] a `dcbz` is handled like a store and
/// bypasses none of the store queues, so it waits behind a held request as
/// a cacheable store and a `dcbf` do. A load sends no store-queue request.
#[test]
fn a_held_request_holds_a_cacheable_store_a_dcbf_and_a_dcbz_and_no_load() {
    const HOLD: u64 = 1000;
    let mut state = PpuState::new();
    state.set_gpr(11, LINE);
    // (name, instruction, whether the held request holds it)
    let cases = [
        (
            "dcbf",
            I::Dcbf {
                ra: 11,
                rb: 12,
                l: 0,
            },
            true,
        ),
        ("dcbz", I::Dcbz { ra: 11, rb: 12 }, true),
        (
            "lwz",
            I::Lwz {
                rt: 10,
                ra: 11,
                imm: 0,
            },
            false,
        ),
        (
            "stw",
            I::Stw {
                rs: 10,
                ra: 11,
                imm: 0,
            },
            true,
        ),
    ];
    for (name, insn, held) in cases {
        let mut timing = PpeTiming::new();
        timing.tables.request_hold = HOLD;
        let (ops, _) = classify(&insn, &state);
        let issue = timing.issue_cycle(0x1000, &ops[0]);
        assert_eq!(
            issue >= HOLD,
            held,
            "{name} issues at {issue} with the request held to {HOLD}"
        );
    }
}

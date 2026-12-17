//! The L2's read-and-claim machines, which the two PPE threads share.
//!
//! [CBE-Handbook p:140 s:6.1.5] the two PPE threads share the L2.
//! [CBE-Handbook p:143 s:6.1.5.6] the L2 has six read-and-claim state machines, and two of them never work on one congruence class at once.

use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_exec::{L2Task, PpeIssuePressure};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The first line the sibling stores to, in L2 congruence class 0.
const LINE: u64 = 0x100_0000;
/// The bytes between two lines in one L2 congruence class.
const L2_SET_STRIDE: u64 = k::PPU_L2_SETS as u64 * k::PPU_CACHE_LINE_BYTES;
/// A line in L2 congruence class 64, which no sibling store here touches.
const OTHER_CLASS: u64 = LINE + 64 * k::PPU_CACHE_LINE_BYTES;

const SYNC: I = I::Sync { l: 0 };
const ADDI: I = I::Addi {
    rt: 3,
    ra: 4,
    imm: 1,
};

/// A store to the line at the address in r12.
const STW_R12: I = I::Stw {
    rs: 10,
    ra: 12,
    imm: 0,
};

fn state(own_line: u64) -> PpuState {
    let mut state = PpuState::new();
    state.set_gpr(11, LINE);
    state.set_gpr(12, own_line);
    state
}

/// Retires `insns` once as straight-line code into `timing`, and returns
/// the issue cycle of each op. The data ERAT holds the 4 KB block of each
/// line here first, so no store waits for a translation.
fn retire(timing: &mut PpeTiming, own_line: u64, insns: &[I]) -> Vec<u64> {
    for ea in [LINE, LINE + L2_SET_STRIDE, OTHER_CLASS] {
        timing.caches_mut().touch_translation(ea, Some(ea));
    }
    let state = state(own_line);
    let mut cycles = Vec::new();
    for (i, insn) in insns.iter().enumerate() {
        let at = 0x1000 + 4 * i as u64;
        let (ops, n) = classify(insn, &state);
        let issued = timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        cycles.extend_from_slice(&issued[..n]);
    }
    cycles
}

/// `n` stores, each to the next line from [`LINE`].
fn store_misses(n: usize) -> Vec<I> {
    (0..n)
        .map(|i| I::Stw {
            rs: 10,
            ra: 11,
            imm: (i as i16) * k::PPU_CACHE_LINE_BYTES as i16,
        })
        .collect()
}

/// The pressure of a sibling that retired `n` store misses from [`LINE`].
fn sibling(n: usize) -> PpeIssuePressure {
    let mut timing = PpeTiming::new();
    retire(&mut timing, LINE, &store_misses(n));
    timing.pressure()
}

/// The shortest of the sibling's tasks, in cycles from the cycle they
/// arrive at.
fn shortest(p: &PpeIssuePressure) -> u64 {
    let busy = p.l2_tasks.iter().filter(|t| t.remaining != 0);
    busy.map(|t| u64::from(t.remaining)).min().unwrap_or(0)
}

#[test]
fn a_store_miss_waits_for_a_machine_the_siblings_tasks_hold() {
    // Each row:
    // - the store misses the sibling retired;
    // - the `addi` this thread retires before the sibling's tasks arrive;
    // - the `addi` this thread retires before the same tasks arrive
    //   again, as in a second batch with no sibling step between, or
    //   `None` for one arrival;
    // - the runnable siblings;
    // - the line this thread's store misses;
    // - whether the store waits for the sibling's shortest task;
    // - whether the store finds every machine busy.
    let rows = [
        (1, 0, None, 1, LINE + L2_SET_STRIDE, true, false),
        (1, 0, None, 1, OTHER_CLASS, false, false),
        (1, 0, Some(8), 1, LINE + L2_SET_STRIDE, true, false),
        (1, 8, None, 1, LINE + L2_SET_STRIDE, true, false),
        (5, 0, None, 1, OTHER_CLASS, false, false),
        (6, 0, None, 0, OTHER_CLASS, false, false),
        (6, 0, None, 1, OTHER_CLASS, true, true),
    ];
    for (misses, lead, again, siblings, own_line, held, full) in rows {
        let p = sibling(misses);
        assert_eq!(
            p.l2_tasks.iter().filter(|t| t.remaining != 0).count(),
            misses
        );
        // The sibling's tasks start from this thread's cycle when they
        // first arrive.
        let run = |pressure| {
            let mut timing = PpeTiming::new();
            retire(&mut timing, own_line, &vec![ADDI; lead]);
            let arrival = timing.now();
            assert_eq!(arrival > 0, lead > 0);
            timing.set_siblings(siblings, pressure);
            if let Some(n) = again {
                retire(&mut timing, own_line, &vec![ADDI; n]);
                assert!(timing.now() > arrival);
                timing.set_siblings(siblings, pressure);
            }
            let cycles = retire(&mut timing, own_line, &[STW_R12]);
            (arrival, cycles, timing.tables.rc_done())
        };
        let (arrival, cycles, done) = run(p);
        let (_, free, free_done) = run(without_tasks(p));
        assert_eq!(cycles.len(), 1);
        assert_eq!(cycles[0], free[0]);
        let wait = if held {
            (arrival + shortest(&p)).saturating_sub(cycles[0])
        } else {
            0
        };
        assert_eq!(wait > 0, held);
        assert_eq!(
            done,
            free_done + wait + u64::from(full) * k::PPU_STORE_MISS_RC_FULL_CYCLES,
            "{misses} sibling store misses, {siblings} siblings, line {own_line:#x}",
        );
    }
}

/// `p` with every machine free.
fn without_tasks(p: PpeIssuePressure) -> PpeIssuePressure {
    PpeIssuePressure {
        l2_tasks: PpeIssuePressure::NONE.l2_tasks,
        ..p
    }
}

#[test]
fn a_sync_waits_for_the_longest_task_of_a_runnable_sibling() {
    let p = sibling(6);
    let longest = p.l2_tasks.iter().map(|t| u64::from(t.remaining)).max();
    let longest = longest.expect("the sibling keeps six tasks");
    // Each row: the runnable siblings when the sync retires, after one
    // sibling's tasks arrived; and whether the sync waits for them.
    let rows = [(0, false), (1, true)];
    for (siblings, waits) in rows {
        let run = |pressure| {
            let mut timing = PpeTiming::new();
            let arrival = timing.now();
            timing.set_siblings(1, pressure);
            timing.set_siblings(siblings, pressure);
            (arrival, retire(&mut timing, OTHER_CLASS, &[SYNC, ADDI]))
        };
        let (arrival, held) = run(p);
        let (_, free) = run(without_tasks(p));
        assert_eq!(held.len(), 2);
        assert_eq!(held[0], free[0]);
        assert!(
            arrival + longest > free[0],
            "the task outlasts the sync's issue"
        );
        let wait = if waits {
            arrival + longest - free[0]
        } else {
            0
        };
        assert_eq!(held[1], free[1] + wait, "{siblings} siblings");
    }
}

#[test]
fn the_pressure_carries_each_pending_task_longest_first() {
    let mut timing = PpeTiming::new();
    let cycles = retire(&mut timing, LINE, &store_misses(2));
    assert_eq!(cycles.len(), 2);
    let now = timing.now();
    let task = |issue: u64, class| L2Task {
        remaining: (issue + k::PPU_STORE_MISS_FETCH_CYCLES - now) as u32,
        class,
    };
    let mut want = [L2Task::FREE; k::PPU_L2_RC_MACHINES];
    want[0] = task(cycles[0] + k::PPU_L2_MISS_REQUEST_CYCLES, 1);
    want[1] = task(cycles[0], 0);
    assert!(want[0] > want[1]);
    assert_eq!(timing.pressure().l2_tasks, want);
}

#[test]
fn the_pressure_carries_at_most_one_tasks_cycles_of_a_machine_far_ahead() {
    let longest = super::super::LONGEST_RC_TASK;
    let mut timing = PpeTiming::new();
    let now = timing.now();
    // Each row: the cycles the machine's time lies past the thread's, and
    // the remaining cycles the pressure carries.
    let rows = [
        (longest - 1, longest - 1),
        (longest, longest),
        (longest + 1, longest),
        (1_000_000, longest),
    ];
    for (ahead, remaining) in rows {
        timing.tables.rc_free[0] = now + ahead;
        timing.tables.classes[0] = 3;
        let want = L2Task {
            remaining: remaining as u32,
            class: 3,
        };
        assert_eq!(timing.pressure().l2_tasks[0], want, "{ahead} cycles ahead");
    }
}

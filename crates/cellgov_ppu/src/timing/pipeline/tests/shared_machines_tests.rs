//! The L2's read-and-claim machines, which the two PPE threads share.
//!
//! [CBE-Handbook p:140 s:6.1.5] the two PPE threads share the L2.
//! [CBE-Handbook p:143 s:6.1.5.6] the L2 has six read-and-claim state machines, and two of them never work on one congruence class at once.

use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::timing::{classify, PpeTiming};
use cellgov_exec::{L2Task, L2TaskKind, PpeIssuePressure};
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

/// The pressure of a sibling whose six machines lie far past its cycle,
/// before and after it retires one more `addi`.
fn backlog() -> (PpeIssuePressure, PpeIssuePressure) {
    let mut timing = PpeTiming::new();
    retire(&mut timing, LINE, &[ADDI]);
    let now = timing.now();
    let t = &mut *timing.tables;
    for (class, (free, slot)) in t.rc_free.iter_mut().zip(&mut t.classes).enumerate() {
        *free = now + 1_000_000;
        *slot = class as u64;
    }
    let before = timing.pressure();
    retire(&mut timing, LINE, &[ADDI]);
    assert!(timing.now() > now);
    (before, timing.pressure())
}

#[test]
fn a_sync_waits_for_the_longest_task_of_a_runnable_sibling() {
    let six = sibling(6);
    let (before, after) = backlog();
    assert_eq!(before.l2_tasks, after.l2_tasks, "the cut tasks repeat");
    assert_ne!(before.l2_epoch, after.l2_epoch);
    let longest = |p: &PpeIssuePressure| p.l2_tasks.iter().map(|t| u64::from(t.remaining)).max();
    // The `addi` that take this thread past a task's cycles.
    let gap = 2 * super::super::LONGEST_RC_TASK as usize;
    // Each row:
    // - the sibling's pressure at the first arrival and at the second;
    // - the `addi` this thread retires between the two arrivals;
    // - the runnable siblings at the second arrival;
    // - whether the tasks start again from the second arrival;
    // - whether the sync waits for them.
    let rows = [
        (six, six, 0, 0, false, false),
        (six, six, 0, 1, false, true),
        (before, before, gap, 1, false, false),
        (before, after, gap, 1, true, true),
    ];
    for (first, second, lead, siblings, again, waits) in rows {
        let run = |first, second| {
            let mut timing = PpeTiming::new();
            let first_at = timing.now();
            timing.set_siblings(1, first);
            retire(&mut timing, OTHER_CLASS, &vec![ADDI; lead]);
            let second_at = timing.now();
            timing.set_siblings(siblings, second);
            let cycles = retire(&mut timing, OTHER_CLASS, &[SYNC, ADDI]);
            (first_at, second_at, cycles)
        };
        let (first_at, second_at, held) = run(first, second);
        let (.., free) = run(without_tasks(first), without_tasks(second));
        assert_eq!(held.len(), 2);
        assert_eq!(held[0], free[0]);
        let longest = longest(&second).expect("the sibling keeps six tasks");
        if lead > 0 {
            assert!(second_at > first_at + longest, "the first tasks end first");
        }
        let start = if again { second_at } else { first_at };
        let wait = if siblings > 0 {
            (start + longest).saturating_sub(free[0])
        } else {
            0
        };
        assert_eq!(wait > 0, waits, "{lead} addi, {siblings} siblings");
        assert_eq!(held[1], free[1] + wait, "{lead} addi, {siblings} siblings");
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
        kind: L2TaskKind::Store,
    };
    let mut want = [L2Task::FREE; k::PPU_L2_RC_MACHINES];
    want[0] = task(cycles[0] + k::PPU_L2_MISS_REQUEST_CYCLES, 1);
    want[1] = task(cycles[0], 0);
    assert!(want[0] > want[1]);
    assert_eq!(timing.pressure().l2_tasks, want);
}

#[test]
fn the_pressure_carries_the_six_longest_of_the_six_machines_and_the_spare_machine_s_load() {
    let mut timing = PpeTiming::new();
    retire(&mut timing, LINE, &[ADDI]);
    let now = timing.now();
    let task = |remaining: u64, class: u32, kind| L2Task {
        remaining: remaining as u32,
        class,
        kind,
    };
    // Each row: the spare machine's remaining cycles, and the six tasks
    // the pressure carries, longest first. The machines hold touches of
    // 10 to 60 cycles, and the spare machine a load.
    let machines = [60, 50, 40, 30, 20, 10].map(|r| task(r, r as u32 / 10, L2TaskKind::Touch));
    let rows = [
        (5, machines),
        (
            100,
            [
                task(100, 7, L2TaskKind::Reload),
                machines[0],
                machines[1],
                machines[2],
                machines[3],
                machines[4],
            ],
        ),
    ];
    for (spare, want) in rows {
        let t = &mut *timing.tables;
        let machines = t.rc_free.iter_mut().zip(&mut t.classes).zip(&mut t.tasks);
        for (i, ((free, class), kind)) in machines.enumerate() {
            *free = now + 10 * (i as u64 + 1);
            *class = i as u64 + 1;
            *kind = L2TaskKind::Touch;
        }
        t.spare_free = now + spare;
        t.spare_class = 7;
        assert_eq!(timing.pressure().l2_tasks, want, "spare {spare} ahead");
    }
}

#[test]
fn the_pressure_carries_at_most_one_tasks_cycles_of_a_machine_far_ahead_and_the_cycle_it_cut_at() {
    let longest = super::super::LONGEST_RC_TASK;
    let mut timing = PpeTiming::new();
    retire(&mut timing, LINE, &[ADDI]);
    let now = timing.now();
    assert!(now > 0);
    // Each row: whether the task is the spare machine's load rather than
    // the first machine's, the cycles its time lies past the thread's, the
    // remaining cycles the pressure carries, and whether the pressure's
    // L2 epoch is the thread's cycle.
    let rows = [
        (false, longest - 1, longest - 1, false),
        (false, longest, longest, false),
        (false, longest + 1, longest, true),
        (false, 1_000_000, longest, true),
        (true, longest, longest, false),
        (true, longest + 1, longest, true),
    ];
    for (spare, ahead, remaining, cut) in rows {
        let t = &mut *timing.tables;
        let (machine, spare_free) = if spare {
            (0, now + ahead)
        } else {
            (now + ahead, 0)
        };
        t.rc_free[0] = machine;
        t.classes[0] = 3;
        t.spare_free = spare_free;
        t.spare_class = 3;
        let want = L2Task {
            remaining: remaining as u32,
            class: 3,
            kind: if spare {
                L2TaskKind::Reload
            } else {
                L2TaskKind::Flush
            },
        };
        let p = timing.pressure();
        assert_eq!(p.l2_tasks[0], want, "spare {spare}, {ahead} cycles ahead");
        assert_eq!(
            p.l2_epoch,
            if cut { now } else { 0 },
            "spare {spare}, {ahead} cycles ahead"
        );
    }
}

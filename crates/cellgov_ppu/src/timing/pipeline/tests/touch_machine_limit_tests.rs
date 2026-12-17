//! A load's fetch from memory takes the read-and-claim machine that this
//! thread's touches leave free while they keep more machines busy than
//! their limit.
//!
//! [CBE-Handbook p:143 s:6.1.5.6] The CIU_ModeSetup register limits the read-and-claim machines that prefetches use.

use super::{claim_rc_machine, fetches_done, own_full, reload_free_for};
use crate::timing::pipeline::{RcTask, Tables};
use crate::timing::PpeTiming;
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The real address of the fetched line, in L2 congruence class 0.
const LINE: u64 = 0x100_0000;
/// The cycle of the fetch.
const AT: u64 = 100;
/// The cycle every busy machine completes its task.
const FREE: u64 = AT + 300;

/// A fresh model whose machines hold `tasks`, each until [`FREE`], on
/// lines of classes 1 to 6, the first machine's line in `first_class`.
fn busy(tasks: [RcTask; k::PPU_L2_RC_MACHINES], first_class: u64) -> PpeTiming {
    let mut timing = PpeTiming::new();
    let t: &mut Tables = &mut timing.tables;
    t.rc_free = [FREE; k::PPU_L2_RC_MACHINES];
    t.tasks = tasks;
    for (i, class) in t.classes.iter_mut().enumerate() {
        *class = i as u64 + 1;
    }
    t.classes[0] = first_class;
    timing
}

#[test]
fn a_load_waits_only_for_the_spare_machine_while_touches_keep_more_than_their_limit() {
    use RcTask::{Reload, Touch};
    let n = k::PPU_L2_RC_MACHINES;
    assert_eq!(k::PPU_TOUCH_RC_MACHINES, n - 1, "the rows fill the limit");
    // Each row: the machines' tasks, the class of the first machine's
    // line, the cycle the spare machine is free, the fetch's kind, and
    // the cycle the fetch can start.
    let rows: [([RcTask; k::PPU_L2_RC_MACHINES], u64, u64, RcTask, u64); 6] = [
        ([Touch; 6], 1, 0, Reload, AT),
        ([Touch; 6], 1, 0, Touch, FREE),
        ([Touch; 6], 1, FREE + 50, Reload, FREE + 50),
        (
            [Touch, Touch, Touch, Touch, Touch, Reload],
            1,
            0,
            Reload,
            FREE,
        ),
        // With the touches back at their limit, the spare machine's load,
        // on the load's congruence class, still holds the load.
        (
            [Touch, Touch, Touch, Touch, Touch, Reload],
            1,
            FREE + 50,
            Reload,
            FREE + 50,
        ),
        // A machine on the load's congruence class still holds the load.
        ([Touch; 6], 0, 0, Reload, FREE),
    ];
    for (tasks, first_class, spare, kind, want) in rows {
        let mut timing = busy(tasks, first_class);
        timing.tables.spare_free = spare;
        assert_eq!(
            reload_free_for(&timing.tables, AT, LINE, kind),
            want,
            "{kind:?} fetch after {tasks:?}, first class {first_class}, spare {spare}",
        );
    }
}

#[test]
fn a_load_past_the_touch_limit_keeps_each_running_touch_s_record() {
    let mut timing = busy([RcTask::Touch; 6], 1);
    let before = timing.tables.clone();
    let cycles = k::PPU_LOAD_MISS_RC_CYCLES;
    let start = claim_rc_machine(&mut timing.tables, AT, LINE, cycles, RcTask::Reload);
    assert_eq!(start, AT);
    let t = &timing.tables;
    assert_eq!(
        (t.rc_free, t.classes, t.tasks),
        (before.rc_free, before.classes, before.tasks),
    );
    assert_eq!((t.spare_free, t.spare_class), (AT + cycles, 0));
    // A store's fetch waits for the spare machine's fetch.
    assert_eq!(fetches_done(t, AT, &[RcTask::Reload]), AT + cycles);
    // A second load past the limit waits for the first on the spare
    // machine, and still keeps each touch's record.
    let second = claim_rc_machine(&mut timing.tables, AT, LINE, cycles, RcTask::Reload);
    assert_eq!(second, AT + cycles);
    let t = &timing.tables;
    assert_eq!(
        (t.rc_free, t.classes, t.tasks),
        (before.rc_free, before.classes, before.tasks),
    );
    assert_eq!(t.spare_free, AT + 2 * cycles);
}

#[test]
fn five_touches_and_the_spare_machine_s_load_keep_every_machine_busy() {
    let mut timing = busy([RcTask::Touch; 6], 1);
    let t = &mut timing.tables;
    t.rc_free[5] = 0;
    t.tasks[5] = RcTask::Flush;
    t.spare_free = FREE + 50;
    t.spare_class = 7;
    assert!(own_full(t, AT));
    assert_eq!(reload_free_for(t, AT, LINE, RcTask::Touch), FREE);
    t.spare_free = 0;
    assert!(!own_full(t, AT));
    assert_eq!(reload_free_for(t, AT, LINE, RcTask::Touch), AT);
}

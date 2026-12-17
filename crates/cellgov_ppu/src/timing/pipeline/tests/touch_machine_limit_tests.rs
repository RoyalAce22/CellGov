//! A load's fetch from memory takes the read-and-claim machine that the
//! two threads' touches leave free while they keep more machines busy
//! than their limit.
//!
//! [CBE-Handbook p:143 s:6.1.5.6] The CIU_ModeSetup register limits the read-and-claim machines that prefetches use.

use super::{claim_rc_machine, fetches_done, own_full, reload_free_for};
use crate::timing::pipeline::{L2TaskKind, Tables};
use crate::timing::PpeTiming;
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The real address of the fetched line, in L2 congruence class 0.
const LINE: u64 = 0x100_0000;
/// The cycle of the fetch.
const AT: u64 = 100;
/// The cycle at which every busy machine completes its task.
const FREE: u64 = AT + 300;

/// The kind of each read-and-claim machine's task.
type Machines = [L2TaskKind; k::PPU_L2_RC_MACHINES];

/// A row of the spare-machine table: the machines' tasks, the class of the
/// first machine's line, the cycle the spare machine is free and its
/// line's class, the fetch's kind, a runnable sibling's tasks, and the
/// cycle the fetch can start.
type Row = (Machines, u64, u64, u64, L2TaskKind, Option<Machines>, u64);

/// A fresh model whose machines hold `tasks`, each until [`FREE`], on
/// lines of classes 1 to 6, the first machine's line in `first_class`.
fn busy(tasks: [L2TaskKind; k::PPU_L2_RC_MACHINES], first_class: u64) -> PpeTiming {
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
fn a_load_waits_for_the_spare_machine_or_a_sooner_machine_while_touches_keep_more_than_their_limit()
{
    use L2TaskKind::{Flush, Reload, Store, Touch};
    let n = k::PPU_L2_RC_MACHINES;
    assert_eq!(k::PPU_TOUCH_RC_MACHINES, n - 1, "the rows fill the limit");
    let five = [Touch, Touch, Touch, Touch, Touch, Reload];
    let three = [Touch, Touch, Touch, Reload, Reload, Reload];
    // A sibling's tasks are each busy to `FREE`.
    let rows: [Row; 9] = [
        ([Touch; 6], 1, 0, 7, Reload, None, AT),
        ([Touch; 6], 1, 0, 7, Touch, None, FREE),
        ([Touch; 6], 1, FREE - 50, 7, Reload, None, FREE - 50),
        // A touch's machine frees before the spare machine does.
        ([Touch; 6], 1, FREE + 50, 7, Reload, None, FREE),
        (five, 1, 0, 7, Reload, None, FREE),
        // With the touches back at their limit, the spare machine's load,
        // on the load's congruence class, still holds the load.
        (five, 1, FREE + 50, 0, Reload, None, FREE + 50),
        // A machine on the load's congruence class still holds the load.
        ([Touch; 6], 0, 0, 7, Reload, None, FREE),
        // The sibling's touches count against the same limit, and its
        // other tasks do not.
        (
            three,
            1,
            0,
            7,
            Reload,
            Some([Touch, Touch, Touch, Flush, Flush, Flush]),
            AT,
        ),
        (
            three,
            1,
            0,
            7,
            Reload,
            Some([Store, Store, Store, Reload, Reload, Flush]),
            FREE,
        ),
    ];
    for (tasks, first_class, spare, spare_class, kind, sibling, want) in rows {
        let mut timing = busy(tasks, first_class);
        let t = &mut timing.tables;
        t.spare_free = spare;
        t.spare_class = spare_class;
        if let Some(kinds) = sibling {
            t.sibling_rc_free = [FREE; k::PPU_L2_RC_MACHINES];
            t.sibling_kinds = kinds;
            t.sibling_classes = [11, 12, 13, 14, 15, 16];
        }
        assert_eq!(
            reload_free_for(&timing.tables, AT, LINE, kind),
            want,
            "{kind:?} fetch after {tasks:?}, first class {first_class}, \
             spare {spare} in class {spare_class}, sibling {sibling:?}",
        );
    }
}

#[test]
fn a_load_past_the_touch_limit_keeps_each_running_touch_s_record_and_the_next_load_takes_the_first_one_freed(
) {
    let mut timing = busy([L2TaskKind::Touch; 6], 1);
    let before = timing.tables.clone();
    let cycles = k::PPU_LOAD_MISS_RC_CYCLES;
    assert!(AT + cycles > FREE, "the spare machine's load ends last");
    let class_7 = LINE + 7 * k::PPU_CACHE_LINE_BYTES;
    let start = claim_rc_machine(&mut timing.tables, AT, class_7, cycles, L2TaskKind::Reload);
    assert_eq!(start, AT);
    let t = &timing.tables;
    assert_eq!(
        (t.rc_free, t.classes, t.tasks),
        (before.rc_free, before.classes, before.tasks),
    );
    assert_eq!((t.spare_free, t.spare_class), (AT + cycles, 7));
    // A store's fetch and a `sync` wait for the spare machine's fetch.
    assert_eq!(fetches_done(t, AT, &[L2TaskKind::Reload]), AT + cycles);
    assert_eq!(t.rc_done(), AT + cycles);
    // A second load waits for the first touch's machine to free, sooner
    // than the spare machine. The touches are back at their limit then,
    // so it takes that touch's record.
    let second = claim_rc_machine(&mut timing.tables, AT, LINE, cycles, L2TaskKind::Reload);
    assert_eq!(second, FREE);
    let t = &timing.tables;
    let mut want = before.clone();
    want.rc_free[0] = FREE + cycles;
    want.classes[0] = 0;
    want.tasks[0] = L2TaskKind::Reload;
    assert_eq!(
        (t.rc_free, t.classes, t.tasks),
        (want.rc_free, want.classes, want.tasks),
    );
    assert_eq!(t.spare_free, AT + cycles);
}

#[test]
fn a_load_on_the_cycle_a_touch_ends_takes_that_touch_s_record() {
    let mut timing = busy([L2TaskKind::Touch; 6], 1);
    timing.tables.rc_free[0] = AT;
    let cycles = k::PPU_LOAD_MISS_RC_CYCLES;
    let start = claim_rc_machine(&mut timing.tables, AT, LINE, cycles, L2TaskKind::Reload);
    assert_eq!(start, AT);
    let t = &timing.tables;
    assert_eq!(
        (t.rc_free[0], t.tasks[0]),
        (AT + cycles, L2TaskKind::Reload)
    );
    assert_eq!(t.spare_free, 0);
}

#[test]
fn five_touches_and_the_spare_machine_s_load_keep_every_machine_busy() {
    let mut timing = busy([L2TaskKind::Touch; 6], 1);
    let t = &mut timing.tables;
    t.rc_free[5] = 0;
    t.tasks[5] = L2TaskKind::Flush;
    t.spare_free = FREE + 50;
    t.spare_class = 7;
    assert!(own_full(t, AT));
    assert_eq!(reload_free_for(t, AT, LINE, L2TaskKind::Touch), FREE);
    t.spare_free = AT;
    assert!(!own_full(t, AT), "a machine that ends at the cycle is free");
    t.spare_free = 0;
    assert!(!own_full(t, AT));
    assert_eq!(reload_free_for(t, AT, LINE, L2TaskKind::Touch), AT);
    // A touch's machine that ends at the cycle is free too.
    t.spare_free = FREE + 50;
    t.rc_free[0] = AT;
    assert!(
        !own_full(t, AT),
        "four busy touches and the spare leave a machine free"
    );
}

#[test]
fn the_spare_machine_s_load_counts_among_the_sibling_s_tasks() {
    let mut timing = PpeTiming::new();
    let t = &mut timing.tables;
    t.spare_free = 700;
    t.spare_class = 7;
    for (i, (free, class)) in t
        .sibling_rc_free
        .iter_mut()
        .zip(&mut t.sibling_classes)
        .enumerate()
    {
        *free = 100 * (i as u64 + 1);
        *class = 10 + i as u64;
    }
    // Seven own tasks (six free, the spare's to 700) and the sibling's six
    // (100 to 600): the first machine frees at the second sibling task.
    assert_eq!(reload_free_for(t, AT, LINE, L2TaskKind::Touch), 200);
}

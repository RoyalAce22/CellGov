use super::{DeratClass, L2Task, PpeIssuePressure};
use cellgov_event::UnitId;

/// A list of tasks from `(remaining, class)` pairs, padded with free machines.
fn tasks(list: &[(u32, u32)]) -> [L2Task; 6] {
    let mut out = [L2Task::FREE; 6];
    for (slot, &(remaining, class)) in out.iter_mut().zip(list) {
        *slot = L2Task {
            remaining,
            class,
            ..L2Task::FREE
        };
    }
    out
}

/// The data ERAT classes from `(class, ways, uses)` triples; every other
/// class holds no entry.
fn derat(list: &[(usize, u8, u32)]) -> [DeratClass; 32] {
    let mut out = [DeratClass::EMPTY; 32];
    for &(class, ways, uses) in list {
        out[class] = DeratClass {
            ways,
            uses,
            ..DeratClass::EMPTY
        };
    }
    out
}

#[test]
fn the_larger_of_two_pressures_takes_each_field_from_either_and_adds_their_l2_epochs() {
    let a = PpeIssuePressure {
        cycles: 1,
        vsu_cycles: 4,
        multiply_cycles: 5,
        divide_cycles: 1,
        divide_fraction: 200,
        multiply_hold_share: 0,
        vscr_cycles: 2,
        drain_cycles: 1,
        queue_cycles: 6,
        fence_cycles: 0,
        kernel_share: 200,
        issue_interval: 700,
        window_cycles: 0,
        l2_tasks: tasks(&[(400, 7), (300, 9), (90, 2), (10, 4)]),
        l2_epoch: u64::MAX - 99,
        derat: derat(&[(0, 1, 5), (3, 2, u32::MAX), (5, 1, 0)]),
        // The higher thread id, so that only the larger count of ways
        // makes a's entries the larger.
        derat_source: Some(UnitId::new(5)),
    };
    let b = PpeIssuePressure {
        cycles: 3,
        vsu_cycles: 2,
        multiply_cycles: 2,
        divide_cycles: 2,
        divide_fraction: 16,
        multiply_hold_share: 128,
        vscr_cycles: 9,
        drain_cycles: 4,
        queue_cycles: 1,
        fence_cycles: 3,
        kernel_share: 10,
        issue_interval: 300,
        window_cycles: 98,
        l2_tasks: tasks(&[(350, 1), (300, 11), (200, 5), (90, 3), (20, 6)]),
        l2_epoch: 250,
        derat: derat(&[(0, 2, 3), (3, 0, 2), (7, 1, 1)]),
        derat_source: Some(UnitId::new(3)),
    };
    let want = PpeIssuePressure {
        cycles: 3,
        vsu_cycles: 4,
        multiply_cycles: 5,
        // The divide stall comes whole from b: 2 + 16/256 cycles, more than
        // a's 1 + 200/256.
        divide_cycles: 2,
        divide_fraction: 16,
        multiply_hold_share: 128,
        vscr_cycles: 9,
        drain_cycles: 4,
        queue_cycles: 6,
        fence_cycles: 3,
        kernel_share: 200,
        issue_interval: 700,
        window_cycles: 98,
        // The six longest tasks of the nine, longest first; on equal
        // cycles the larger class first.
        l2_tasks: tasks(&[(400, 7), (350, 1), (300, 11), (300, 9), (200, 5), (90, 3)]),
        // The epochs add and wrap, so a step of either thread changes them.
        l2_epoch: 150,
        // The ERAT entries come whole from a: 4 ways against b's 3.
        derat: a.derat,
        derat_source: a.derat_source,
    };
    assert_eq!(a.max(b), want);
    assert_eq!(b.max(a), want);
    assert_eq!(a.max(PpeIssuePressure::NONE), a);
    // On the same ways a named thread wins over none, and then the lower
    // thread id, whatever the arrays hold.
    let erat = |p: PpeIssuePressure| (p.derat, p.derat_source);
    for (source, winner) in [
        (None, erat(b)),
        (
            Some(UnitId::new(1)),
            (derat(&[(0, 1, 9), (3, 2, 0)]), Some(UnitId::new(1))),
        ),
        (Some(UnitId::new(9)), erat(b)),
    ] {
        let tied = PpeIssuePressure {
            derat: derat(&[(0, 1, 9), (3, 2, 0)]),
            derat_source: source,
            ..a
        };
        assert_eq!(erat(b.max(tied)), winner, "{source:?}");
        assert_eq!(erat(tied.max(b)), winner, "{source:?}");
    }
    // With no thread named on either side, the larger array is the larger,
    // so the merge does not depend on the order of the two.
    let unnamed = PpeIssuePressure {
        derat_source: None,
        ..b
    };
    let tied = PpeIssuePressure {
        derat: derat(&[(0, 1, 9), (3, 2, 0)]),
        derat_source: None,
        ..a
    };
    assert_eq!(unnamed.max(tied).derat, b.derat);
    assert_eq!(tied.max(unnamed).derat, b.derat);
    // On the same whole cycles the larger fraction is the larger stall.
    let c = PpeIssuePressure {
        divide_fraction: 200,
        l2_tasks: PpeIssuePressure::NONE.l2_tasks,
        l2_epoch: 0,
        derat: PpeIssuePressure::NONE.derat,
        ..b
    };
    let want = PpeIssuePressure {
        l2_tasks: b.l2_tasks,
        l2_epoch: b.l2_epoch,
        derat: b.derat,
        ..c
    };
    assert_eq!(b.max(c), want);
    assert_eq!(c.max(b), want);
}

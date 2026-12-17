use super::{L2Task, PpeIssuePressure};

/// A list of tasks from `(remaining, class)` pairs, padded with free machines.
fn tasks(list: &[(u32, u32)]) -> [L2Task; 6] {
    let mut out = [L2Task::FREE; 6];
    for (slot, &(remaining, class)) in out.iter_mut().zip(list) {
        *slot = L2Task { remaining, class };
    }
    out
}

#[test]
fn the_larger_of_two_pressures_takes_each_field_from_either() {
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
    };
    assert_eq!(a.max(b), want);
    assert_eq!(b.max(a), want);
    assert_eq!(a.max(PpeIssuePressure::NONE), a);
    // On the same whole cycles the larger fraction is the larger stall.
    let c = PpeIssuePressure {
        divide_fraction: 200,
        l2_tasks: PpeIssuePressure::NONE.l2_tasks,
        ..b
    };
    let want = PpeIssuePressure {
        l2_tasks: b.l2_tasks,
        ..c
    };
    assert_eq!(b.max(c), want);
    assert_eq!(c.max(b), want);
}

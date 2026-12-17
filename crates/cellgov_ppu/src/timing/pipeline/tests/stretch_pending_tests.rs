//! A sibling's stall delays the pending times of one thread.
//!
//! The issue model's rule, from [`stretch_pending`]'s own contract: a
//! time is pending when it is later than the start of the stall. No
//! capture times a pending time that equals the start, so these tests
//! hold the rule as the model states it: a time at the start does not
//! move, and a time one cycle later does.

use super::pressure::stretch_pending;
use crate::timing::PpeTiming;

/// The cycle the stalled instruction begins.
const BEGAN: u64 = 1000;
/// The length of the sibling's stall.
const STALLED: u64 = 100;

/// One array of pending times: where a test writes a time into it, and
/// where it reads that time back.
struct Pending {
    name: &'static str,
    set: fn(&mut PpeTiming, u64),
    get: fn(&PpeTiming) -> u64,
}

/// Every array `stretch_pending` moves, in name order.
const PENDING: [Pending; 14] = [
    Pending {
        name: "addr_ready",
        set: |t, v| t.core.addr_ready[3] = v,
        get: |t| t.core.addr_ready[3],
    },
    Pending {
        name: "class_busy_from",
        set: |t, v| t.tables.class_busy[2].from = v,
        get: |t| t.tables.class_busy[2].from,
    },
    Pending {
        name: "class_busy_until",
        set: |t, v| t.tables.class_busy[2].until = v,
        get: |t| t.tables.class_busy[2].until,
    },
    Pending {
        name: "flush_queued",
        set: |t, v| t.tables.flush_queued = v,
        get: |t| t.tables.flush_queued,
    },
    Pending {
        name: "l2_request",
        set: |t, v| t.tables.l2_request = v,
        get: |t| t.tables.l2_request,
    },
    Pending {
        name: "l2_request_free",
        set: |t, v| t.tables.l2_request_free = v,
        get: |t| t.tables.l2_request_free,
    },
    Pending {
        name: "miss",
        set: |t, v| t.core.miss[3] = v,
        get: |t| t.core.miss[3],
    },
    Pending {
        name: "rc_free",
        set: |t, v| t.tables.rc_free[3] = v,
        get: |t| t.tables.rc_free[3],
    },
    Pending {
        name: "ready",
        set: |t, v| t.core.ready[3] = v,
        get: |t| t.core.ready[3],
    },
    Pending {
        name: "request_hold",
        set: |t, v| t.tables.request_hold = v,
        get: |t| t.tables.request_hold,
    },
    Pending {
        name: "sibling_rc_free",
        set: |t, v| t.tables.sibling_rc_free[3] = v,
        get: |t| t.tables.sibling_rc_free[3],
    },
    Pending {
        name: "spare_free",
        set: |t, v| t.tables.spare_free = v,
        get: |t| t.tables.spare_free,
    },
    Pending {
        name: "store_done",
        set: |t, v| t.tables.stores[1].done = v,
        get: |t| t.tables.stores[1].done,
    },
    Pending {
        name: "unit_free",
        set: |t, v| t.core.unit_free[2] = v,
        get: |t| t.core.unit_free[2],
    },
];

/// The array's time after a stall at [`BEGAN`], having held `time`.
fn stretched(array: &Pending, time: u64) -> u64 {
    let mut timing = PpeTiming::new();
    (array.set)(&mut timing, time);
    stretch_pending(&mut timing.core, &mut timing.tables, BEGAN, STALLED);
    (array.get)(&timing)
}

#[test]
fn a_siblings_stall_delays_only_the_times_later_than_the_start_of_the_stall() {
    // Each row: the time before the stall, and the time after it.
    let times = [
        (BEGAN - 1, BEGAN - 1),
        (BEGAN, BEGAN),
        (BEGAN + 1, BEGAN + 1 + STALLED),
    ];
    for array in &PENDING {
        for (before, after) in times {
            assert_eq!(
                stretched(array, before),
                after,
                "{} held {before} at a stall from {BEGAN}",
                array.name,
            );
        }
    }
}

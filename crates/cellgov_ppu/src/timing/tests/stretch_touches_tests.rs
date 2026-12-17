//! A sibling's stall delays the pending times a touch leaves in the
//! caches.
//!
//! The rule is [`Caches::stretch_touches`]'s own contract: a time is
//! pending when it is later than the start of the stall. A time at the
//! start does not move, and a time one cycle later does.

use super::Caches;

/// The cycle the stalled instruction begins.
const BEGAN: u64 = 1000;
/// The length of the sibling's stall.
const STALLED: u64 = 100;
/// A real line number no other test row shares.
const LINE: u64 = 5;

/// One array of pending times: where a test writes a time into it, and
/// where it reads that time back.
struct Pending {
    name: &'static str,
    set: fn(&mut Caches, u64),
    get: fn(&Caches) -> u64,
}

/// Every array or field of `Caches` that `stretch_touches` moves and a
/// test can reach, in name order.
const PENDING: [Pending; 5] = [
    Pending {
        name: "full_hold",
        set: |c, v| c.full_hold = v,
        get: |c| c.full_hold,
    },
    Pending {
        name: "held",
        set: |c, v| c.held.record(0, LINE, v),
        get: |c| c.held.after(0, LINE),
    },
    Pending {
        name: "reload_free",
        set: |c, v| c.reload_free[3] = v,
        get: |c| c.reload_free[3],
    },
    Pending {
        name: "touch_queue",
        set: |c, v| c.touch_queue[1] = v,
        get: |c| c.touch_queue[1],
    },
    Pending {
        name: "touched",
        set: |c, v| c.touched.record(0, LINE, v),
        get: |c| c.touched.after(0, LINE),
    },
];

/// The array's time after a stall at [`BEGAN`], when it held `time` before.
fn stretched(array: &Pending, time: u64) -> u64 {
    let mut caches = Caches::new();
    (array.set)(&mut caches, time);
    caches.stretch_touches(BEGAN, STALLED);
    (array.get)(&caches)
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

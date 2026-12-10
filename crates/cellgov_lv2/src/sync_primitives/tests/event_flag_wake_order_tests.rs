//! The order in which `set_and_wake` walks the waiters of a FIFO and a
//! priority event flag.

use super::*;

/// The one bit every waiter of class 32 of the `lv2_event_flag_wake_order`
/// probe waits for.
const BIT: u64 = 0x8;

/// Park three waiters at `priorities` on one flag, each for [`BIT`] with
/// the OR rule and the clear-requested-bits rule, as class 32 of the
/// `lv2_event_flag_wake_order` probe does. Return the park index of the
/// waiter each of three single-bit sets wakes.
fn wake_order_of(order: EventFlagWakeOrder, priorities: [i32; 3]) -> Vec<usize> {
    let threads = [
        PpuThreadId::new(0x0100_0001),
        PpuThreadId::new(0x0100_0002),
        PpuThreadId::new(0x0100_0003),
    ];
    let priority_of = |t: PpuThreadId| match threads.iter().position(|&x| x == t) {
        Some(k) => priorities[k],
        None => panic!("unknown thread {t:?}"),
    };
    let mut t = EventFlagTable::new();
    t.create_with_order(1, 0, order).unwrap();
    assert_eq!(t.lookup(1).unwrap().wake_order(), order);
    for (k, &thread) in threads.iter().enumerate() {
        t.enqueue_waiter(
            1,
            thread,
            BIT,
            EventFlagWaitMode::OrClear,
            0x1000 * k as u32,
        )
        .unwrap();
    }
    let mut woken = Vec::new();
    for _ in 0..threads.len() {
        let [wake] = t.set_and_wake(1, BIT, priority_of).unwrap()[..] else {
            panic!("one set wakes one waiter");
        };
        woken.push(threads.iter().position(|&x| x == wake.thread).unwrap());
    }
    woken
}

#[test]
fn a_set_wakes_waiters_in_the_order_of_the_flag_protocol() {
    // (order, priority of each park index, park index woken by each set).
    // The first two rows are the console capture of
    // `lv2_event_flag_wake_order` classes 33 and 32. The third holds a
    // negative priority, which a root process may set: it is the most
    // urgent. The fourth holds a tie, which the park order breaks, as
    // class A of `lv2_event_flag_wake_ties` does.
    for (order, priorities, expected) in [
        (EventFlagWakeOrder::Fifo, [1002, 998, 1000], vec![0, 1, 2]),
        (
            EventFlagWakeOrder::Priority,
            [1002, 998, 1000],
            vec![1, 2, 0],
        ),
        (EventFlagWakeOrder::Priority, [1002, 998, -1], vec![2, 1, 0]),
        (
            EventFlagWakeOrder::Priority,
            [1000, 1002, 1000],
            vec![0, 2, 1],
        ),
    ] {
        assert_eq!(
            wake_order_of(order, priorities),
            expected,
            "{order:?} {priorities:?}"
        );
    }
}

/// An event flag with no waiter, as its lanes stood before a flag told
/// its wake order: the bits and the initial bits.
struct FlagWithoutWakeOrder {
    bits: u64,
    init: u64,
}

impl LaneValue for FlagWithoutWakeOrder {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.bits);
        lanes.lane(2, 0, self.init);
    }
}

#[test]
fn a_fifo_flag_hashes_as_before_the_wake_order_and_a_priority_flag_differs() {
    let before = cellgov_mem::lanes::value_term(
        source::EVENT_FLAG,
        7,
        &FlagWithoutWakeOrder { bits: 5, init: 5 },
    );
    let partial = |order| {
        let mut t = EventFlagTable::new();
        t.create_with_order(7, 5, order).unwrap();
        t.sync_partial()
    };
    assert_eq!(partial(EventFlagWakeOrder::Fifo), before);
    assert_ne!(partial(EventFlagWakeOrder::Priority), before);
}

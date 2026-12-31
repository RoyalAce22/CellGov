//! The DEC = 0 write of an interprocessor interrupt to a running thread,
//! and of the return of a thread that the interrupt wakes from a `pause`.

use std::rc::Rc;

use cellgov_lv1::{ThreadInterrupt, ThreadResume};
use cellgov_time::GuestTicks;

use super::{runtime, Log, Shared, Step, Thread, EE_SET_MSR};

#[test]
fn an_interrupt_that_clears_dec_writes_0_at_the_later_of_the_run_s_time_and_the_thread_s_clock() {
    // The runtime reads the decrementer at the later of the two times, so it
    // applies lv1's DEC = 0 at that time. lv1's handler writes it for a
    // running thread
    // [OFW-4.93 lv1 a:0x1B88-0x1BA0], and the `hrfid` return for a woken one
    // [OFW-4.93 lv1 a:0x1094-0x109C].
    // The run's time, the thread's clock, whether the interrupt ends a
    // `pause`, whether it clears DEC, and the writes. An interrupt reaches a
    // running thread whose clock is before the run's time only when a scheduler
    // ran the caller ahead.
    let rows = [
        (0x10, 0x8, false, true, vec![(0, 0x10)]),
        (0x10, 0x10, false, true, vec![(0, 0x10)]),
        (0x10, 0x8, true, true, vec![(0, 0x10)]),
        (0x10, 0x100, false, false, vec![]),
        (0x10, 0x100, false, true, vec![(0, 0x100)]),
        (0x10, 0x100, true, false, vec![]),
        (0x10, 0x100, true, true, vec![(0, 0x100)]),
    ];
    for (time, clock, paused, clears_decrementer, writes) in rows {
        let mut rt = runtime();
        let thread_1 = Shared::default();
        let seen = Rc::clone(&thread_1);
        let unit = rt.register_unit_with(move |id| Thread {
            id,
            thread: 1,
            script: vec![Step::Spin],
            next: 0,
            seen,
            other: None,
            log: Log::default(),
            msr: EE_SET_MSR,
        });
        rt.time = GuestTicks::new(time);
        rt.registry.set_clock(unit, GuestTicks::new(clock));
        // The mark of a scheduler that ran the caller ahead.
        rt.input_ahead = clock < time;
        if paused {
            rt.resume_paused_thread(&ThreadResume {
                thread: 1,
                external: None,
                clears_decrementer,
            });
        } else {
            rt.interrupt_running_thread(&ThreadInterrupt {
                thread: 1,
                external: None,
                clears_decrementer,
            });
        }
        assert_eq!(
            thread_1.borrow().decrementer_writes,
            writes,
            "time {time:#x} clock {clock:#x} paused {paused} clears {clears_decrementer}"
        );
    }
}

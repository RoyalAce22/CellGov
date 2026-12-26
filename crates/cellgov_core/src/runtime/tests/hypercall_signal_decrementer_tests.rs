//! The DEC = 0 write of an interprocessor interrupt.

use std::rc::Rc;

use cellgov_lv1::ThreadInterrupt;
use cellgov_time::GuestTicks;

use super::{runtime, Log, Shared, Step, Thread, EE_SET_MSR};

#[test]
fn an_interrupt_that_clears_dec_writes_0_at_the_later_of_the_run_s_time_and_the_thread_s_clock() {
    // The runtime read the decrementer at that time, so lv1's DEC = 0
    // [OFW-4.93 lv1 a:0x1B88-0x1BA0] holds there.
    // The run's time, the thread's clock, whether the handler clears DEC, and
    // the writes.
    let rows = [
        (0x10, 0x8, true, vec![(0, 0x10)]),
        (0x10, 0x100, false, vec![]),
        (0x10, 0x100, true, vec![(0, 0x100)]),
    ];
    for (time, clock, clears_decrementer, writes) in rows {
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
        rt.interrupt_running_thread(&ThreadInterrupt {
            thread: 1,
            external: None,
            clears_decrementer,
        });
        assert_eq!(
            thread_1.borrow().decrementer_writes,
            writes,
            "time {time:#x} clock {clock:#x} clears {clears_decrementer}"
        );
    }
}

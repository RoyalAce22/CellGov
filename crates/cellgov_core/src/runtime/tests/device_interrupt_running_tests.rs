//! A device answer interrupts the plug thread that runs when the line is
//! high, as the hypervisor's answer to a raised line names it.

use super::*;

/// Thread 1 runs with EE set when the line is high, so the hypervisor's
/// answer interrupts it and resumes no paused thread: a resume would make
/// a unit runnable, and the scheduler would hear that the step woke
/// others. The thread takes the external interrupt at its next step,
/// once: the outlet stays pending, so no later sample raises it again.
///
/// lv1 does these steps:
/// - It sends a running thread other than its own an interprocessor
///   interrupt [OFW-4.93 lv1 a:0x2C663C-0x2C6650]
///   [OFW-4.93 lv1 a:0x2C6720-0x2C672C].
/// - Its handler enters the external interrupt vector when the mask and
///   the status shadow share a bit [OFW-4.93 lv1 a:0x1A84-0x1AD4] and
///   MSR\[EE\] is set [OFW-4.93 lv1 a:0x1870-0x187C]
///   [OFW-4.93 lv1 a:0x188C-0x18BC] [OFW-4.93 lv1 a:0x1AF8-0x1B10]
///   [OFW-4.93 lv1 a:0x1B3C-0x1B84].
#[test]
fn a_high_line_interrupts_the_running_plug_thread_once() {
    let mut rt = runtime_with(&[(DEVICE, HIGH)]);
    let steps = Rc::new(RefCell::new(Vec::new()));
    rt.set_scheduler(WakeLog {
        inner: LowestClockScheduler::new(),
        steps: Rc::clone(&steps),
    });
    rt.route_register_line(DEVICE, INTERRUPT);
    bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
    let paused = Shared::default();
    paused.borrow_mut().paused = true;
    let script = vec![Step::AwaitPause, Step::AwaitPause];
    let thread_1 = register(&mut rt, 1, script, Some(paused));
    run(&mut rt);
    let seen = thread_1.borrow();
    assert_eq!(seen.interrupts, 1);
    let woke: Vec<bool> = steps.borrow().iter().map(|&(_, _, woke)| woke).collect();
    assert_eq!(woke, [false; 4], "the two awaits, the take and the finish");
    assert!(!seen.external);
    assert!(pending(&rt, OUTLET));
    assert_eq!(rt.hypervisor().refusal(), None);
}

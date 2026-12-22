//! A device answer interrupts the running plug thread when its line is high.
//!
//! Facts: `lv1.interrupt.raise_function.6`, `topic:lv1.dispatch.external_interrupt_handler`, `topic:lv1.interrupt.mediated_external_interrupt_take`, `topic:hw.ppu_interrupt.mediated_external_interrupt`.

use super::*;

#[test]
fn a_high_line_interrupts_the_running_plug_thread_once() {
    // The scheduler records a thread resume as a wake. The outlet stays pending after the take.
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

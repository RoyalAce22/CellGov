//! An event that the hypervisor refuses before the tick of a commit stops the
//! run, and the commit gives no device line to the hypervisor.

use super::super::display_clock::{outlet_on, runtime_with_context, set_due};
use super::*;

/// The time of the display event, inside the step of thread 1.
const EVENT: u64 = 10;

#[test]
fn a_refused_event_before_the_sample_leaves_the_high_line_unsampled() {
    // Each row: the thread whose plug the display event raises, and whether
    // the commit raises the outlet of the device line. Thread 0 registered no
    // bitmap, so the hypervisor refuses the raise on its plug.
    for (thread, sampled) in [(0, false), (1, true)] {
        let mut rt = runtime_with_context(PLUG_BIT);
        rt.hypervisor
            .apply_change_unchecked(outlet_on(thread).into());
        set_due(&mut rt, EVENT);
        declare_files(&mut rt, &[(DEVICE, HIGH)]);
        rt.route_register_line(DEVICE, INTERRUPT);
        bind(&mut rt, INTERRUPT, OUTLET, OTHER_PLUG);
        register(&mut rt, 1, vec![Step::Idle(2 * EVENT)], None);
        let mut step = rt.step().expect("the step");

        rt.commit_step(&mut step).expect("commit");

        let refusal = (!sampled).then_some(StepError::HypercallRefused);
        assert_eq!(rt.landed_refusal(), refusal, "thread {thread}");
        assert_eq!(pending(&rt, OUTLET), sampled, "thread {thread}");
    }
}

//! A `gpu_context_free` that comes after the time of a display event, with the
//! clock of another thread at the event or before it.

use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_FREE;
use cellgov_ps3_abi::lv1::gpu::gpu_context_handle;

use super::*;

/// The time of the display event.
const EVENT: u64 = 10;

/// The time of the free, which comes after the event.
const FREE: u64 = 20;

#[test]
fn a_context_free_after_a_display_event_runs_after_it_or_stops_while_a_clock_holds_it_back() {
    // Each row: the ticks that the other thread ran before the call, and
    // whether the event can fire before the call.
    for (ran, fires) in [(EVENT, true), (EVENT - 1, false)] {
        let mut rt = runtime_with_context(PLUG_BIT);
        set_due(&mut rt, EVENT);
        let never = Shared::default();
        // The other thread goes on after the call.
        let script = vec![Step::Idle(ran), Step::AwaitPause];
        register(&mut rt, 1, script, Some(never));
        let args = [GPU_CONTEXT_FREE, gpu_context_handle(0), 0, 0, 0, 0, 0, 0, 0];
        let free = Step::CallCosting(FREE, SEND_SC, args);
        register(&mut rt, 0, vec![free], None);
        for _ in 0..2 {
            let mut step = rt.step().expect("a step");
            rt.commit_step(&mut step).expect("commit");
        }
        let gpu = rt.hypervisor().groups().gpu();
        assert_eq!(gpu.contexts().is_empty(), fires, "ran {ran}");
        if fires {
            assert_eq!(rt.hypervisor().refusal(), None);
            assert_eq!(next_event(&rt), None);
            continue;
        }
        let Some(HypercallRefusal::UnmodelledInput { number, what, .. }) =
            rt.hypervisor().refusal()
        else {
            panic!("{:?}", rt.hypervisor().refusal());
        };
        assert_eq!(number, GPU_CONTEXT_FREE);
        assert_eq!(
            what,
            "a gpu_context_free of a context after the time of a display event or of the end of a \
             flip timer that CellGov did not give yet: lv1 handles that event before the call"
        );
        assert_eq!(next_event(&rt), Some(EVENT));
        assert_eq!(rt.step().err(), Some(StepError::HypercallRefused));
    }
}

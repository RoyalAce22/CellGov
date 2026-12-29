//! A call that comes after the time of a display event, with the clock of
//! another thread at the event or before it.

use cellgov_ps3_abi::lv1::call::{
    DID_UPDATE_INTERRUPT_MASK, DISCONNECT_IRQ_PLUG_EXT, END_OF_INTERRUPT_EXT, GPU_CONTEXT_FREE,
};
use cellgov_ps3_abi::lv1::gpu::gpu_context_handle;

use super::*;

/// The ticks from the end of the `pause` step to the display event.
const EVENT: u64 = 10;

/// The ticks that the call costs. The call ends after the event.
const CALL: u64 = 20;

/// The number of the thread that is behind. It has no plug.
const BEHIND: u8 = 2;

#[test]
fn a_call_after_a_display_event_runs_after_it_or_stops_while_a_clock_holds_it_back() {
    // Each row: the call, and its refusal. Thread 1 waits in a `pause`, and
    // the display event raises its plug.
    let rows: [(u64, [u64; 3], &str); 4] = [
        (
            GPU_CONTEXT_FREE,
            [gpu_context_handle(0), 0, 0],
            "a gpu_context_free of a context after the time of a display event or of the end of a \
             flip timer that CellGov did not give yet: lv1 handles that event before the call",
        ),
        (
            DISCONNECT_IRQ_PLUG_EXT,
            [1, 1, PLUG],
            "a disconnect_irq_plug_ext of a plug after the time of an event on its port or irq \
             outlet that CellGov did not give yet: lv1 handles that event before the call",
        ),
        (
            END_OF_INTERRUPT_EXT,
            [1, 1, PLUG],
            "an end_of_interrupt_ext of a plug after the time of an event on its port or irq \
             outlet that CellGov did not give yet: lv1 handles that event before the call",
        ),
        (
            DID_UPDATE_INTERRUPT_MASK,
            [1, 1, 0],
            "a did_update_interrupt_mask for a paused thread after the time of an event on one of \
             its plugs that CellGov did not give yet: lv1 handles that event before the call",
        ),
    ];
    for (number, inputs, refusal) in rows {
        // The ticks that the other thread ran before the call, and whether the
        // event can fire before the call.
        for (ran, fires) in [(EVENT, true), (EVENT - 1, false)] {
            let row = format!("call {number}, ran {ran}");
            let mut rt = runtime_with_context(PLUG_BIT);
            let paused = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
            // The decrementer stays positive.
            paused.borrow_mut().decrementer = u32::MAX >> 1;
            let mut step = rt.step().expect("the pause");
            rt.commit_step(&mut step).expect("commit");
            let start = rt.time().raw();
            set_due(&mut rt, start + EVENT);
            let never = Shared::default();
            // The other thread goes on after the call.
            let script = vec![Step::Idle(ran), Step::AwaitPause];
            register(&mut rt, BEHIND, script, Some(never));
            let mut args = [number, 0, 0, 0, 0, 0, 0, 0, 0];
            args[1..4].copy_from_slice(&inputs);
            let step = Step::CallCosting(CALL, SEND_SC, args);
            let caller = register(&mut rt, 0, vec![step], None);
            while caller.borrow().writes.is_empty() || rt.time().raw() < start + CALL {
                let mut step = rt.step().expect("a step before the end of the call");
                rt.commit_step(&mut step).expect("commit");
            }
            let woken = rt.hypervisor().groups().interrupt().paused().thread(1);
            assert_eq!(woken.is_none(), fires, "{row}");
            let gpu = rt.hypervisor().groups().gpu();
            let freed = fires && number == GPU_CONTEXT_FREE;
            assert_eq!(gpu.contexts().is_empty(), freed, "{row}");
            if fires {
                assert_eq!(rt.hypervisor().refusal(), None, "{row}");
                assert!(next_event(&rt).is_none_or(|event| event > start + CALL));
                // The caller, the third unit, did not run again, so the
                // status of its call is still pending.
                let status = rt.registry_mut().drain_syscall_return(UnitId::new(2));
                assert_eq!(status, Some(0), "{row}");
                continue;
            }
            let Some(HypercallRefusal::UnmodelledInput {
                number: refused,
                what,
                ..
            }) = rt.hypervisor().refusal()
            else {
                panic!("{row}: {:?}", rt.hypervisor().refusal());
            };
            assert_eq!((refused, what), (number, refusal), "{row}");
            assert_eq!(next_event(&rt), Some(start + EVENT), "{row}");
            assert_eq!(rt.step().err(), Some(StepError::HypercallRefused), "{row}");
        }
    }
}

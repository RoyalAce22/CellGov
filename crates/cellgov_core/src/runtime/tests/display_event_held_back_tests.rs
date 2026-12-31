//! A call that comes after the time of a display event, with the clock of
//! another thread before the event, at it, or at the call.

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
fn a_call_after_a_display_event_runs_after_it_wherever_the_clock_of_another_thread_is() {
    // Thread 1 waits in a `pause`, and the display event raises its plug.
    let rows: [(u64, [u64; 3]); 4] = [
        (GPU_CONTEXT_FREE, [gpu_context_handle(0), 0, 0]),
        (DISCONNECT_IRQ_PLUG_EXT, [1, 1, PLUG]),
        (END_OF_INTERRUPT_EXT, [1, 1, PLUG]),
        (DID_UPDATE_INTERRUPT_MASK, [1, 1, 0]),
    ];
    for (number, inputs) in rows {
        // The ticks that the other thread ran before the call.
        for ran in [EVENT - 1, EVENT, CALL] {
            let row = format!("call {number}, ran {ran}");
            let mut rt = runtime_with_context(PLUG_BIT);
            let script = vec![call(SEND_SC, PAUSE, &[1]), Step::Idle(CALL)];
            let paused = register(&mut rt, 1, script, None);
            // The decrementer stays positive.
            paused.borrow_mut().decrementer = u32::MAX >> 1;
            let mut step = rt.step().expect("the pause");
            rt.commit_step(&mut step).expect("commit");
            let start = rt.time().raw();
            set_due(&mut rt, start + EVENT);
            // The other thread goes on after the call.
            let script = vec![Step::Idle(ran), Step::AwaitPause];
            register(&mut rt, BEHIND, script, Some(Shared::default()));
            let mut args = [number, 0, 0, 0, 0, 0, 0, 0, 0];
            args[1..4].copy_from_slice(&inputs);
            let step = Step::CallCosting(CALL, SEND_SC, args);
            let (caller, _) = spawn(&mut rt, 0, vec![step], None, KERNEL_MSR, 0);
            for _ in 0..STEP_CAP {
                if rt.registry.has_syscall_return(caller) {
                    break;
                }
                let mut step = rt.step().expect("a step before the answer");
                rt.commit_step(&mut step).expect("commit");
            }

            assert_eq!(rt.hypervisor().refusal(), None, "{row}");
            let status = rt.registry_mut().drain_syscall_return(caller);
            assert_eq!(status, Some(0), "{row}");
            let woken = rt.hypervisor().groups().interrupt().paused().thread(1);
            assert_eq!(woken, None, "{row}");
            let gpu = rt.hypervisor().groups().gpu();
            let freed = number == GPU_CONTEXT_FREE;
            assert_eq!(gpu.contexts().is_empty(), freed, "{row}");
            assert!(next_event(&rt).is_none_or(|event| event > start + CALL));
        }
    }
}

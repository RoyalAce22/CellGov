//! An interrupt call that comes after the time of a drive command, with the
//! clock of another thread at the command's time or before it.

use cellgov_ps3_abi::lv1::call::{
    DID_UPDATE_INTERRUPT_MASK, DISCONNECT_IRQ_PLUG_EXT, END_OF_INTERRUPT_EXT,
};

use super::*;

/// The ticks from the end of the `pause` step to the completion.
const EVENT: u64 = 10;

/// The ticks that the call costs. The call ends after the completion.
const CALL: u64 = 20;

/// The time of the disk request, after the end of each run.
const DISK_DUE: u64 = 1_000_000;

/// The number of the thread that is behind. It has no plug.
const BEHIND: u8 = 2;

#[test]
fn an_interrupt_call_stops_while_a_clock_holds_a_due_drive_command_back() {
    // Each row: the call, and its refusal. Thread 1 waits in a `pause`, and
    // the completion raises its plug.
    let rows: [(u64, [u64; 3], &str); 4] = [
        (
            CONFIGURE_IRQ_STATE_BITMAP,
            [1, 1, BITMAP + 0x100],
            "a configure_irq_state_bitmap for a thread after the time of an event on one of its \
             plugs that CellGov did not give yet: lv1 handles that event before the call",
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
        // drive can complete the command before the call.
        for (ran, completes) in [(EVENT, true), (EVENT - 1, false)] {
            let row = format!("call {number}, ran {ran}");
            let mut rt = runtime_with_request(DISK_DUE);
            let paused = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
            // The decrementer stays positive.
            paused.borrow_mut().decrementer = u32::MAX >> 1;
            let mut step = rt.step().expect("the pause");
            rt.commit_step(&mut step).expect("commit");
            let start = rt.time().raw();
            send_query(&mut rt, start + EVENT);
            // The other thread goes on after the call.
            let script = vec![Step::Idle(ran), Step::AwaitPause];
            register(&mut rt, BEHIND, script, Some(Shared::default()));
            let mut args = [number, 0, 0, 0, 0, 0, 0, 0, 0];
            args[1..4].copy_from_slice(&inputs);
            let step = Step::CallCosting(CALL, SEND_SC, args);
            let caller = register(&mut rt, 0, vec![step], None);
            for _ in 0..STEP_CAP {
                if !caller.borrow().writes.is_empty() && rt.time().raw() >= start + CALL {
                    break;
                }
                let mut step = rt.step().expect("a step before the end of the call");
                rt.commit_step(&mut step).expect("commit");
            }
            assert!(rt.time().raw() >= start + CALL, "{row}");
            let storage = rt.hypervisor().groups().storage();
            let waits = storage.next_device_command().map(|query| query.due.raw());
            assert_eq!(waits, (!completes).then_some(start + EVENT), "{row}");
            assert_eq!(only_request(&rt), request(DISK_DUE), "{row}");
            if completes {
                assert_eq!(rt.hypervisor().refusal(), None, "{row}");
                // The caller, the third unit, did not run again, so the
                // status of its call is still pending.
                let status = rt.registry_mut().drain_syscall_return(UnitId::new(2));
                assert_eq!(status, Some(0), "{row}");
                continue;
            }
            let refused = HypercallRefusal::UnmodelledInput {
                number,
                unit: UnitId::new(2),
                pc: SEND_SC,
                what: refusal,
            };
            assert_eq!(rt.hypervisor().refusal(), Some(refused), "{row}");
            assert_eq!(rt.step().err(), Some(StepError::HypercallRefused), "{row}");
        }
    }
}

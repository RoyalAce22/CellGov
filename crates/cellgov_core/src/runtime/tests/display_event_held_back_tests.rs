//! The order of display events against hypervisor calls and thread clocks.

use cellgov_lv1::GpuMemoryAllocation;
use cellgov_ps3_abi::lv1::call::{
    DID_UPDATE_INTERRUPT_MASK, DISCONNECT_IRQ_PLUG_EXT, END_OF_INTERRUPT_EXT,
    GPU_CONTEXT_ATTRIBUTE, GPU_CONTEXT_FREE,
};
use cellgov_ps3_abi::lv1::end_of_interrupt::END_OF_INTERRUPT_NOT_PENDING_R3;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_context_handle, GPU_ATTRIBUTE_FLIP, GPU_ATTRIBUTE_FLIP_MODE, GPU_CAUSE_FLIP_COMPLETE,
    GPU_DRIVER_INFO_CAUSE_MASK, GPU_FLIP_MODE_DISPLAY_EVENT, GPU_FLIP_MODE_TIMER,
};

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

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "before an event that is due at Some(GuestTicks(20))")]
fn a_call_that_would_reach_the_hypervisor_before_a_due_event_panics_in_a_debug_build() {
    let mut rt = runtime_with_context(0);
    rt.time = GuestTicks::new(CALL);
    set_due(&mut rt, CALL + 1);
    rt.assert_no_event_before_call();
    set_due(&mut rt, CALL);
    rt.assert_no_event_before_call();
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "the hypervisor gets an input of tick 20 while a runnable clock is at")]
fn an_input_that_reaches_the_hypervisor_past_a_lower_clock_panics_in_a_debug_build() {
    let mut rt = runtime(0);
    register(&mut rt, BEHIND, vec![Step::Idle(1)], None);
    rt.time = GuestTicks::new(CALL);
    // Only an input of a scheduler that ran the caller ahead passes.
    rt.input_ahead = true;
    rt.assert_input_in_order();
    rt.input_ahead = false;
    rt.assert_input_in_order();
}

#[test]
fn a_display_event_that_sets_a_flip_timer_again_takes_its_old_end_away() {
    // In flip mode 3, the display event sets the timer of the head: 1419 time
    // base ticks for each of two lines. A time base tick is 40 guest ticks. The flip that
    // waited for the old end completes at the new one.
    // Facts: `lv1.gpu.flips.timer_set`, `lv1.gpu.flips.timer_length`,
    // `lv1.gpu.flips.timer_end`.
    const NEW_END: u64 = FIRST.raw() + 2 * 1419 * 40;
    const OLD_END: u64 = FIRST.raw() + 10;
    let mut rt = runtime_with_context(0);
    // The mask lets no cause through, so no event needs a thread.
    cellgov_lv1::install_gpu_memory(&mut rt.memory, "4.93").expect("the GPU's memory");
    let landed = rt.memory.apply_commit(cause_mask(), &[0; 8]);
    landed.expect("the cause mask");
    let mut flips = GpuFlips::default();
    flips.heads[1].next = 0x1000;
    flips.heads[1].waits_for_timer = true;
    flips.heads[1].timer = Some(GuestTicks::new(OLD_END));
    let changes = [
        GpuChange::FlipModeSet { head: 1, mode: 3 },
        GpuChange::FlipsSet(flips),
    ];
    for change in changes {
        rt.hypervisor.apply_change_unchecked(change.into());
    }
    // Each row: the time up to which events fire, whether the flip completed,
    // and the end of the timer that is left.
    let rows = [
        (OLD_END, false, Some(NEW_END)),
        (NEW_END - 1, false, Some(NEW_END)),
        (NEW_END, true, None),
    ];
    for (tick, completed, left) in rows {
        rt.fire_due_events(GuestTicks::new(tick));
        assert_eq!(rt.hypervisor().refusal(), None, "{tick}");
        let gpu = rt.hypervisor().groups().gpu();
        let causes = gpu.controls()[&0].interrupt_causes;
        let done = causes & 1 << (GPU_CAUSE_FLIP_COMPLETE + 1) != 0;
        assert_eq!(done, completed, "{tick}");
        let timer = gpu.flips().next_timer().map(GuestTicks::raw);
        assert_eq!(timer, left, "{tick}");
    }
}

/// A change of head 1 or of the cause mask that makes the display event signal
/// the context's outlet.
#[derive(Debug, Clone, Copy)]
enum Opens {
    /// A flip in flip mode 2, which completes at the event.
    Flip,
    /// Flip mode 2 for a flip that waits in a mode whose flip ends with a timer.
    FlipMode,
    /// A store that lets the cause of the display event through.
    CauseMask,
}

impl Opens {
    /// The state before the change, in which the event signals no outlet.
    fn prepare(self, rt: &mut Runtime) {
        let mut changes = Vec::new();
        match self {
            Self::Flip => changes.push(GpuChange::MemoryAllocated {
                slot: 0,
                allocation: GpuMemoryAllocation {
                    lpar_address: 0,
                    shares: Default::default(),
                },
            }),
            Self::FlipMode => {
                let mut flips = GpuFlips::default();
                flips.heads[1].next = 0x1000;
                let mode = GPU_FLIP_MODE_TIMER;
                changes.push(GpuChange::FlipModeSet { head: 1, mode });
                changes.push(GpuChange::FlipsSet(flips));
            }
            Self::CauseMask => {}
        }
        for change in changes {
            rt.hypervisor.apply_change_unchecked(change.into());
        }
        let open = match self {
            Self::Flip | Self::FlipMode => 1_u64 << (32 + GPU_CAUSE_FLIP_COMPLETE + 1),
            Self::CauseMask => 0,
        };
        let landed = rt.memory.apply_commit(cause_mask(), &open.to_be_bytes());
        landed.expect("the cause mask");
    }

    /// The step of the change, which costs `ticks`.
    fn step(self, ticks: u64) -> Step {
        let attribute = |operation: u32, value: u32| {
            let handle = gpu_context_handle(0);
            let (operation, value) = (u64::from(operation), u64::from(value));
            let args = [
                GPU_CONTEXT_ATTRIBUTE,
                handle,
                operation,
                1,
                value,
                0,
                0,
                0,
                0,
            ];
            Step::CallCosting(ticks, SEND_SC, args)
        };
        match self {
            Self::Flip => attribute(GPU_ATTRIBUTE_FLIP, 0),
            Self::FlipMode => attribute(GPU_ATTRIBUTE_FLIP_MODE, GPU_FLIP_MODE_DISPLAY_EVENT),
            Self::CauseMask => Step::Store(ticks, cause_mask().start().raw(), 1 << 33),
        }
    }
}

/// The doubleword whose high word is the cause mask of the context.
fn cause_mask() -> ByteRange {
    let at = GPU_LV1_AREA_BASE + GPU_DRIVER_INFO_CAUSE_MASK as u64;
    ByteRange::new(GuestAddr::new(at), 8).expect("a doubleword")
}

#[test]
fn an_interrupt_call_finds_the_event_that_a_lagging_thread_opened_before_it() {
    // Facts: `lv1.interrupt.raise_function.3`, `lv1.gpu.interrupt_causes.10`.
    //
    // Each row: the call and its r5. The call reads or changes what the event
    // signals, and lv1 gets the event first:
    // - the disconnect finds a connected plug at the event;
    // - the end of interrupt finds a pending byte;
    // - the registration leaves the bit of the event in the old bitmap.
    let other_bitmap = BITMAP + 0x100;
    let calls = [
        (DISCONNECT_IRQ_PLUG_EXT, PLUG),
        (END_OF_INTERRUPT_EXT, PLUG),
        (CONFIGURE_IRQ_STATE_BITMAP, other_bitmap),
    ];
    for opens in [Opens::Flip, Opens::FlipMode, Opens::CauseMask] {
        for (number, r5) in calls {
            // The change ends before the event, and the call after it. With no
            // change, the event signals nothing.
            for changes in [true, false] {
                let row = format!("{opens:?}, call {number}, changes {changes}");
                let mut rt = runtime_with_context(PLUG_BIT);
                cellgov_lv1::install_gpu_memory(&mut rt.memory, "4.93").expect("the GPU's memory");
                opens.prepare(&mut rt);
                let script = vec![call(SEND_SC, PAUSE, &[1]), Step::Idle(200)];
                let paused = register(&mut rt, 1, script, None);
                // The decrementer stays positive.
                paused.borrow_mut().decrementer = u32::MAX >> 1;
                step(&mut rt);
                let start = rt.time().raw();
                set_due(&mut rt, start + EVENT);
                let args = [number, 1, 1, r5, 0, 0, 0, 0, 0];
                let caller = vec![Step::CallCosting(CALL, SEND_SC, args)];
                let (caller, _) = spawn(&mut rt, 0, caller, None, KERNEL_MSR, 0);
                let change = if changes {
                    opens.step(EVENT / 2)
                } else {
                    Step::Idle(EVENT / 2)
                };
                register(&mut rt, BEHIND, vec![change, Step::Idle(200)], None);
                assert_eq!(step(&mut rt), caller, "{row}");
                for _ in 0..STEP_CAP {
                    if rt.registry.has_syscall_return(caller) {
                        break;
                    }
                    step(&mut rt);
                }

                assert_eq!(rt.hypervisor().refusal(), None, "{row}");
                let status = rt.registry_mut().drain_syscall_return(caller);
                let missed = number == END_OF_INTERRUPT_EXT && !changes;
                let r3 = if missed {
                    END_OF_INTERRUPT_NOT_PENDING_R3
                } else {
                    0
                };
                assert_eq!(status, Some(r3), "{row}");
                let interrupt = rt.hypervisor().groups().interrupt();
                let paused = interrupt.paused().thread(1).is_some();
                assert_eq!(paused, !changes, "{row}");
                // The disconnect clears the bit. The end of interrupt clears it
                // too, and the outlet's node sets it again, because the cause
                // word and the mask still have the event's cause in common.
                // Facts: `lv1.gpu.outlet_node.9`.
                let cleared = number == DISCONNECT_IRQ_PLUG_EXT;
                let status = ByteRange::new(GuestAddr::new(BITMAP), 8).expect("a doubleword");
                let bits = rt.memory.read(status).expect("the old bitmap").to_vec();
                let left = if changes && !cleared { PLUG_BIT } else { 0 };
                assert_eq!(bits, left.to_be_bytes(), "{row}");
            }
        }
    }
}

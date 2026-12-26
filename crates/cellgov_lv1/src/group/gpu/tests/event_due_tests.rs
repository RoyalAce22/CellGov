//! The calls that change what a display event does, while an event before the
//! call is due.

use super::*;
use crate::group::gpu::{attribute, context, context_free, display_frequency, gpu_attribute};

/// The event that is due by the tick of a call.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Due {
    /// Both events come after the call.
    Neither,
    Display,
    FlipTimer,
}

/// A [`flip_machine`] whose events come as `due` says.
fn machine(due: Due) -> Machine {
    let mut machine = flip_machine();
    let after = GuestTicks::new(CALL_TICK + 1);
    let at = GuestTicks::new(CALL_TICK);
    let (display, timer) = match due {
        Due::Neither => (after, after),
        Due::Display => (at, after),
        Due::FlipTimer => (after, at),
    };
    let mut flips = GpuFlips::default();
    flips.heads[1].timer = Some(timer);
    for change in [
        GpuChange::DisplayEventDue(Some(display)),
        GpuChange::FlipsSet(flips),
    ] {
        machine.hv.apply_change_unchecked(change.into());
    }
    machine
}

#[test]
fn a_call_that_changes_what_a_due_event_does_is_refused_by_name() {
    // lv1 runs the flip function, counts the event and raises its cause for
    // each context in its display interrupt handler. A call that comes later
    // finds that work done.
    // Facts: `lv1.gpu.display_event.order`, `lv1.gpu.flips.timer_end`.
    const CONTEXT: u64 = FIRST_CONTEXT;
    // Each row: the call, the refusal while a display event is due, and
    // whether the end of a flip timer gives the refusal too. That end reads no
    // flip mode and no flip check [OFW-4.93 lv1 a:0x2245F4-0x224828].
    let rows: [(u64, &[u64], UnmodelledError, bool); 14] = [
        (
            GPU_CONTEXT_ALLOCATE,
            &[gpu_memory_handle(0), 0x200],
            context::EVENT_DUE,
            true,
        ),
        (GPU_CONTEXT_FREE, &[CONTEXT], context_free::EVENT_DUE, true),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[CONTEXT, 0x101, 1, 4],
            display_frequency::EVENT_DUE_BEFORE_MODE,
            false,
        ),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[CONTEXT, 0x102, 1, 0],
            EVENT_DUE_BEFORE_FLIP,
            true,
        ),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[CONTEXT, 0x103, 0, 0],
            EVENT_DUE_BEFORE_QUEUE,
            true,
        ),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[CONTEXT, 0x103, 1, 0],
            EVENT_DUE_BEFORE_QUEUE,
            true,
        ),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[CONTEXT, 0x109, 0],
            display_frequency::EVENT_DUE_BEFORE_MODE,
            false,
        ),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[CONTEXT, 0x10A, 0, 0, 0],
            attribute::EVENT_DUE_BEFORE_STATUS,
            true,
        ),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[CONTEXT, 0x10A, 1, 0, 0],
            attribute::EVENT_DUE_BEFORE_STATUS,
            true,
        ),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[CONTEXT, 0x400, 0, 7],
            attribute::EVENT_DUE_BEFORE_LABEL,
            true,
        ),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[CONTEXT, 0x400, 1, 7],
            attribute::EVENT_DUE_BEFORE_LABEL,
            true,
        ),
        (
            GPU_ATTRIBUTE,
            &[1, 0, 1],
            gpu_attribute::EVENT_DUE_BEFORE_OUTPUT,
            true,
        ),
        (
            GPU_ATTRIBUTE,
            &[2, 1, 1],
            gpu_attribute::EVENT_DUE_BEFORE_FLIP_CHECK,
            false,
        ),
        (
            GPU_ATTRIBUTE,
            &[3, 0],
            display_frequency::EVENT_DUE_BEFORE_MODE,
            false,
        ),
    ];
    for (number, call, missing, at_timer_end) in rows {
        assert_eq!(machine(Due::Neither).call(number, call), 0);
        for due in [Due::Display, Due::FlipTimer] {
            let mut machine = machine(due);
            if due == Due::FlipTimer && !at_timer_end {
                assert_eq!(machine.call(number, call), 0, "{number} {call:x?}");
                continue;
            }
            let before = machine.hv.groups().clone();
            let disposition = machine.dispatch(number, call);
            let HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) =
                disposition
            else {
                panic!("{number} {call:x?}, {due:?}: {disposition:?}");
            };
            assert_eq!(what, missing.what, "{number} {call:x?}, {due:?}");
            assert_eq!(machine.hv.groups(), &before, "{number} {call:x?}, {due:?}");
        }
    }
}

#[test]
fn a_call_that_changes_nothing_of_a_due_event_is_answered() {
    // Each row: a call that lv1 fails, or one that changes a part that no
    // event reads or writes, and its r3. The index 2 names no display head.
    let rows: [(u64, &[u64], u64); 13] = [
        (GPU_CONTEXT_ALLOCATE, &[0, 0x200], REFUSED_R3),
        (GPU_CONTEXT_FREE, &[0], REFUSED_R3),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[FIRST_CONTEXT, 0x101, 1, 0],
            REFUSED_R3,
        ),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[FIRST_CONTEXT, 0x102, 2, 0],
            REFUSED_R3,
        ),
        (GPU_CONTEXT_ATTRIBUTE, &[FIRST_CONTEXT, 0x103, 2, 0], 0),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[FIRST_CONTEXT, 0x103, 8, 0],
            REFUSED_R3,
        ),
        (GPU_CONTEXT_ATTRIBUTE, &[FIRST_CONTEXT, 0x109, 1], 0),
        (GPU_CONTEXT_ATTRIBUTE, &[FIRST_CONTEXT, 0x10A, 2, 0, 0], 0),
        (
            GPU_CONTEXT_ATTRIBUTE,
            &[FIRST_CONTEXT, 0x10A, 8, 0, 0],
            REFUSED_R3,
        ),
        (GPU_CONTEXT_ATTRIBUTE, &[FIRST_CONTEXT, 0x400, 2, 7], 0),
        (GPU_ATTRIBUTE, &[1, 0, 2], REFUSED_R3),
        (GPU_ATTRIBUTE, &[2, 2, 1], REFUSED_R3),
        // A write of one of the GPU registers from 0x88280.
        // Facts: `lv1.gpu.display_event.no_read_of_88280`.
        (GPU_ATTRIBUTE, &[0x100, 0, 1], 0),
    ];
    for (number, call, r3) in rows {
        for due in [Due::Display, Due::FlipTimer] {
            let given = machine(due).call(number, call);
            assert_eq!(given, r3, "{number} {call:x?}, {due:?}");
        }
    }
}

//! The four calls after the time of an event that the runtime held back.

use super::*;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::segment_completion::fixture::{Inverts, World, OUTLET, PORT};
use crate::group::state::StateChange;
use crate::{
    install_gpu_memory, DeviceBusChange, DeviceCommand, DisplayEvent, GpuChange, GpuContext,
    GpuDisplay, GpuFlips, GpuOpen, GpuRegions, HypercallRefusal, PausedThread, RunningThreads,
    SavedMsrs, StorageChange, StorageDevicePort, StorageRequest, StorageRequestKind,
    GPU_LV1_AREA_BASE,
};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, DmaView, GuestAddr, OwnedBytes, RegisterStore, RegisterWord};
use cellgov_ps3_abi::lv1::call::{
    CONFIGURE_IRQ_STATE_BITMAP, DID_UPDATE_INTERRUPT_MASK, DISCONNECT_IRQ_PLUG_EXT,
    END_OF_INTERRUPT_EXT,
};
use cellgov_ps3_abi::lv1::end_of_interrupt::END_OF_INTERRUPT_NOT_PENDING_R3;
use cellgov_ps3_abi::lv1::gpu::{GPU_CONTEXT_CAUSES_MASKED, GPU_DRIVER_INFO_CAUSE_MASK};
use cellgov_ps3_abi::lv1::interrupt::IRQ_STATE_BITMAP_ALIGNMENT_R3;
use cellgov_ps3_abi::lv1::storage_command::{
    CONTROLLER_QUERY_COMMAND, CONTROLLER_QUERY_DATA_BYTES,
};
use cellgov_ps3_abi::lv1::storage_packet::DRIVE_DEVICE_ID;

/// The address of another interrupt state bitmap than the one that thread 1
/// of a [`World`] has.
const OTHER_BITMAP: u64 = 0x36_9300;

/// The plugs of [`OUTLET`] and [`PORT`] in a [`World`].
const OUTLET_PLUG: u64 = 9;
const PORT_PLUG: u64 = 10;

/// The outlet of a GPU context, the ports of the disk and the drive, and their
/// plugs.
const GPU_OUTLET: u64 = 28;
const GPU_PLUG: u64 = 11;
const DISK: u64 = 3;
const DISK_PORT: u64 = 29;
const DISK_PLUG: u64 = 12;
const DRIVE_PORT: u64 = 30;
const DRIVE_PLUG: u64 = 13;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Event {
    Display,
    FlipTimer,
    Disk,
    /// A disk request that lv1 already completed.
    DiskCompleted,
    Drive,
    /// A command of the drive that lv1 already completed.
    DriveCompleted,
    SegmentStep,
}

/// A [`World`] whose `event` is due `after` ticks after the world's time. The
/// causes of its GPU context start masked when `masked` is set.
fn world(event: Event, after: u64, masked: bool) -> World {
    if event == Event::SegmentStep {
        let mut world = World::started(Inverts::default());
        let due = world.hv.groups().spe().segments().next_event();
        world.now = GuestTicks::new(due.expect("the first step").raw() - after);
        return world;
    }
    let mut world = World::new(None);
    let due = GuestTicks::new(world.now.raw() + after);
    let on = |id, plug: u64| EventReceivePort {
        id,
        connection: Some(IrqStateBitmapKey {
            ppe_id: 1,
            thread: 1,
        }),
        plug: plug as u8,
    };
    let mut changes: Vec<StateChange> = vec![
        InterruptChange::OutletPlugConnect(on(GPU_OUTLET, GPU_PLUG)).into(),
        InterruptChange::PlugConnect(on(DISK_PORT, DISK_PLUG)).into(),
        InterruptChange::PlugConnect(on(DRIVE_PORT, DRIVE_PLUG)).into(),
        GpuChange::Opened {
            open: GpuOpen { r3: 0 },
            regions: GpuRegions {
                local_memory: 0,
                lv1_area: 0,
                kept_area: 0,
                register_area: 0,
            },
        }
        .into(),
        GpuChange::ContextAllocated {
            slot: 0,
            context: GpuContext {
                memory_slot: 0,
                system_mode: if masked { GPU_CONTEXT_CAUSES_MASKED } else { 0 },
            },
        }
        .into(),
        GpuChange::ContextOutletConstructed {
            slot: 0,
            outlet: GPU_OUTLET,
        }
        .into(),
        DeviceBusChange::StorageDevicePortConnected(StorageDevicePort {
            device: DISK,
            port: DISK_PORT,
        })
        .into(),
        DeviceBusChange::StorageDevicePortConnected(StorageDevicePort {
            device: DRIVE_DEVICE_ID,
            port: DRIVE_PORT,
        })
        .into(),
    ];
    changes.push(match event {
        Event::Display => GpuChange::DisplayEventDue(Some(due)).into(),
        Event::FlipTimer => {
            let mut flips = GpuFlips::default();
            flips.heads[1].timer = Some(due);
            flips.heads[1].waits_for_timer = true;
            GpuChange::FlipsSet(flips).into()
        }
        Event::Drive | Event::DriveCompleted => {
            StorageChange::DeviceCommandStarted(DeviceCommand {
                device: DRIVE_DEVICE_ID,
                tag: 0,
                command: CONTROLLER_QUERY_COMMAND,
                data: 0x1_8000,
                data_bytes: CONTROLLER_QUERY_DATA_BYTES,
                data_address: 0x1_8000,
                block: 0,
                block_bytes: 0,
                due,
                completion: (event == Event::DriveCompleted).then_some(0),
                caller: UnitId::new(1),
                pc: 0,
            })
            .into()
        }
        Event::Disk | Event::DiskCompleted | Event::SegmentStep => {
            StorageChange::DeviceRequested(StorageRequest {
                kind: StorageRequestKind::Read,
                device: DISK,
                tag: 0,
                region: 2,
                start: 0,
                count: 1,
                flags: 4,
                buffer: 0x1_8000,
                due,
                completion: (event == Event::DiskCompleted).then_some(0),
                caller: UnitId::new(1),
                pc: 0,
            })
            .into()
        }
    });
    for change in changes {
        world.hv.apply_change_unchecked(change);
    }
    world
}

/// The r3 of the call, or the text of its refusal.
fn given(world: &mut World, number: u64, inputs: [u64; 3]) -> Result<u64, &'static str> {
    match world.dispatch(number, inputs) {
        HypercallDisposition::Answered(answer) => Ok(answer.r3),
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) => Err(what),
        HypercallDisposition::Refused(other) => panic!("{other}"),
    }
}

#[test]
fn a_call_after_the_time_of_an_event_on_its_plug_is_refused_by_name() {
    let events = [
        (Event::Display, &[GPU_PLUG][..]),
        (Event::FlipTimer, &[GPU_PLUG]),
        (Event::Disk, &[DISK_PLUG]),
        (Event::Drive, &[DRIVE_PLUG]),
        (Event::SegmentStep, &[OUTLET_PLUG, PORT_PLUG]),
    ];
    // Each row: the call, its r5 when that is no plug, its r3 with no event
    // due, and its refusal.
    let calls = [
        (
            CONFIGURE_IRQ_STATE_BITMAP,
            Some(OTHER_BITMAP),
            0,
            BEFORE_REGISTRATION,
        ),
        (DISCONNECT_IRQ_PLUG_EXT, None, 0, BEFORE_DISCONNECT),
        (
            END_OF_INTERRUPT_EXT,
            None,
            END_OF_INTERRUPT_NOT_PENDING_R3,
            BEFORE_END,
        ),
        (DID_UPDATE_INTERRUPT_MASK, None, 0, BEFORE_MASK_UPDATE),
    ];
    for (event, plugs) in events {
        for &plug in plugs {
            for (number, r5, r3, missing) in calls {
                let row = format!("{event:?} on plug {plug}, call {number}");
                let inputs = [1, 1, r5.unwrap_or(plug)];
                let mut early = world(event, 1, false);
                assert_eq!(given(&mut early, number, inputs), Ok(r3), "{row}");
                let mut late = world(event, 0, false);
                let before = late.hv.groups().clone();
                let refused = given(&mut late, number, inputs);
                assert_eq!(refused, Err(missing.what), "{row}");
                assert_eq!(late.hv.groups(), &before, "{row}");
            }
        }
    }
}

#[test]
fn a_call_whose_end_a_due_event_does_not_change_is_answered() {
    // lv1's event does nothing for an object with a pending event, and the
    // node list of an outlet gives the event again.
    // Facts: `lv1.interrupt.event_function.2`,
    // `lv1.interrupt.end_of_interrupt_function.11`.
    const NONE: &[u64] = &[];
    const BOTH: &[u64] = &[OUTLET, PORT];
    let (step, disk) = (Event::SegmentStep, Event::Disk);
    // Each row: the event, whether the causes of the GPU context are masked,
    // the pending objects, the call, its r5, and the refusal.
    let rows = [
        (
            step,
            false,
            BOTH,
            CONFIGURE_IRQ_STATE_BITMAP,
            OTHER_BITMAP,
            None,
        ),
        (
            step,
            false,
            BOTH,
            DISCONNECT_IRQ_PLUG_EXT,
            OUTLET_PLUG,
            None,
        ),
        (step, false, BOTH, DISCONNECT_IRQ_PLUG_EXT, PORT_PLUG, None),
        (step, false, BOTH, END_OF_INTERRUPT_EXT, OUTLET_PLUG, None),
        (
            step,
            false,
            BOTH,
            END_OF_INTERRUPT_EXT,
            PORT_PLUG,
            Some(BEFORE_END),
        ),
        (step, false, BOTH, DID_UPDATE_INTERRUPT_MASK, 0, None),
        (disk, false, NONE, DISCONNECT_IRQ_PLUG_EXT, GPU_PLUG, None),
        (
            Event::DiskCompleted,
            false,
            NONE,
            DISCONNECT_IRQ_PLUG_EXT,
            DISK_PLUG,
            None,
        ),
        (
            Event::Drive,
            false,
            NONE,
            DISCONNECT_IRQ_PLUG_EXT,
            DISK_PLUG,
            None,
        ),
        (
            Event::DriveCompleted,
            false,
            NONE,
            DISCONNECT_IRQ_PLUG_EXT,
            DRIVE_PLUG,
            None,
        ),
        (
            Event::Display,
            true,
            NONE,
            DISCONNECT_IRQ_PLUG_EXT,
            GPU_PLUG,
            None,
        ),
    ];
    for (event, masked, pending, number, r5, missing) in rows {
        let mut world = world(event, 0, masked);
        for &id in pending {
            let change = InterruptChange::EventPending(id);
            world.hv.apply_change_unchecked(change.into());
        }
        let expected = missing.map_or(Ok(0), |missing| Err(missing.what));
        let row = format!("{event:?}, call {number}, r5 {r5:#x}, pending {pending:?}");
        assert_eq!(given(&mut world, number, [1, 1, r5]), expected, "{row}");
    }
    // A call that names another thread or another logical PPE reads no object
    // of the event, so it ends as it does with no event due.
    for (ppe_id, thread) in [(1, 0), (2, 1)] {
        for number in [DISCONNECT_IRQ_PLUG_EXT, END_OF_INTERRUPT_EXT] {
            let inputs = [ppe_id, thread, DISK_PLUG];
            let early = given(&mut world(disk, 1, false), number, inputs);
            let late = given(&mut world(disk, 0, false), number, inputs);
            let row = format!("call {number}, PPE {ppe_id}, thread {thread}");
            assert!(early.is_ok(), "{row}: {early:?}");
            assert_eq!(late, early, "{row}");
        }
    }
}

#[test]
fn a_bitmap_call_is_refused_only_when_a_due_event_reads_the_bitmap_or_the_pause_of_its_thread() {
    // The disk's port is on a plug of thread 0, which runs and has no bitmap.
    let mut first = world(Event::Disk, 0, false);
    let port = EventReceivePort {
        id: DISK_PORT,
        connection: Some(IrqStateBitmapKey {
            ppe_id: 1,
            thread: 0,
        }),
        plug: DISK_PLUG as u8,
    };
    let change = InterruptChange::PlugConnect(port);
    first.hv.apply_change_unchecked(change.into());
    let mut second = first.clone();
    let mut paused = first.clone();
    let mut failed = world(Event::Disk, 0, false);
    let number = CONFIGURE_IRQ_STATE_BITMAP;
    // The event tests the mask that a paused thread had, with or without a
    // bitmap.
    let pause = InterruptChange::ThreadPaused(PausedThread {
        thread: 0,
        decrementer_wakes: false,
        decrementer_expiry: None,
    });
    paused.hv.apply_change_unchecked(pause.into());
    let of_paused = given(&mut paused, number, [1, 0, OTHER_BITMAP]);
    assert_eq!(of_paused, Err(BEFORE_REGISTRATION.what));
    assert_eq!(given(&mut first, number, [1, 0, OTHER_BITMAP]), Ok(0));
    let again = given(&mut first, number, [1, 0, OTHER_BITMAP]);
    assert_eq!(again, Err(BEFORE_REGISTRATION.what));
    let other_thread = given(&mut second, number, [1, 1, OTHER_BITMAP]);
    assert_eq!(other_thread, Ok(0));
    let unaligned = given(&mut failed, number, [1, 1, OTHER_BITMAP + 4]);
    assert_eq!(unaligned, Ok(IRQ_STATE_BITMAP_ALIGNMENT_R3));
}

/// The GPU at a disconnect of the plug of its context.
#[derive(Debug, Clone, Copy)]
struct GpuCase {
    event: Event,
    /// The outputs that the display heads show.
    outputs: [u32; 2],
    /// Whether a flip of head 1 waits for `event`.
    flip_waits: bool,
    /// The cause mask of the context.
    mask: u32,
    /// The flip mode of head 1.
    mode: u32,
    /// Whether the flip check of head 1 is on.
    flip_check: bool,
    /// How long after `event` the timer of an earlier flip of each head ends.
    timers: [Option<u64>; 2],
    /// How long after `event` the call comes.
    late: u64,
    /// Whether a device owns the word of the cause mask.
    mask_owned: bool,
}

/// Gives a device the word at the real address `at`.
fn own_word(memory: &mut GuestMemory, at: u64) {
    const FILE: u64 = 0x240_0381_0010;
    fn refuse_stores(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
        false
    }
    fn at_word(words: &[RegisterWord]) -> OwnedBytes {
        let range = ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 4);
        range.map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
    }
    let owned = RegisterWord::known(u32::try_from(at).expect("a word"));
    memory
        .declare_unmodelled(FILE - 0x10, 0x1000)
        .expect("a span");
    memory
        .declare_registers(&[(FILE, owned)], refuse_stores)
        .expect("a register");
    memory
        .declare_register_owner(FILE, at_word)
        .expect("an owner");
}

/// The end of the disconnect, and whether the events before the call signal
/// the outlet of the plug. The second value is `None` when the model refuses
/// an event.
fn gpu_disconnect(case: GpuCase) -> (Result<u64, &'static str>, Option<bool>) {
    let mut world = world(case.event, 0, false);
    install_gpu_memory(&mut world.memory, "4.93").expect("the GPU's memory");
    let mask_at = GPU_LV1_AREA_BASE + GPU_DRIVER_INFO_CAUSE_MASK as u64;
    world.store(mask_at, &case.mask.to_be_bytes());
    if case.mask_owned {
        own_word(&mut world.memory, mask_at);
    }
    let after = |ticks| GuestTicks::new(world.now.raw() + ticks);
    let mut flips = world.hv.groups().gpu().flips().clone();
    flips.heads[1].waits_for_timer = case.flip_waits && case.event == Event::FlipTimer;
    if case.flip_waits && case.event == Event::Display {
        flips.heads[1].next = 0;
    }
    for (head, timer) in case.timers.into_iter().enumerate() {
        if let Some(ticks) = timer {
            flips.heads[head].timer = Some(after(ticks));
            flips.heads[head].waits_for_timer = true;
        }
    }
    let call = after(case.late);
    let display = GpuDisplay {
        outputs: case.outputs,
        flip_checks: [false, case.flip_check],
        ..GpuDisplay::default()
    };
    let mode = GpuChange::FlipModeSet {
        head: 1,
        mode: case.mode,
    };
    for change in [
        mode,
        GpuChange::DisplaySet(display),
        GpuChange::FlipsSet(flips),
    ] {
        world.hv.apply_change_unchecked(change.into());
    }
    let mut fired = world.clone();
    let msrs = SavedMsrs([None, Some(0x8000_0000_0000_8032)]);
    let running = RunningThreads::default();
    let mut signals = Some(false);
    // A display event and two flip timers at most.
    for _ in 0..3 {
        let gpu = fired.hv.groups().gpu();
        let next = [gpu.next_display_event(), gpu.flips().next_timer()];
        let next = next.into_iter().flatten().min();
        let Some(tick) = next.filter(|&tick| tick <= call) else {
            break;
        };
        let due = DisplayEvent {
            unit: UnitId::new(1),
            tick,
            time_base: 0,
        };
        let raised = (fired.hv).raise_display_event(&due, &fired.memory, &msrs, &running);
        signals = raised.ok().map(|_| fired.pending(GPU_OUTLET));
        if signals.is_none() {
            break;
        }
    }
    world.now = call;
    let end = given(&mut world, DISCONNECT_IRQ_PLUG_EXT, [1, 1, GPU_PLUG]);
    (end, signals)
}

#[test]
fn a_gpu_event_stops_a_call_for_each_cause_that_can_be_raised_by_the_call() {
    const BLANK_0: u32 = 1;
    const BLANK: u32 = 1 << 1;
    const FLIP: u32 = 1 << (GPU_CAUSE_FLIP_COMPLETE + 1);
    // Each row: the event, the outputs of the heads, whether a flip of head 1
    // waits for the event, the cause mask, and whether the event signals.
    let rows = [
        (Event::Display, [0, 0], true, BLANK | FLIP, false),
        (Event::Display, [0, 1], false, BLANK, true),
        (Event::Display, [0, 1], false, FLIP, false),
        (Event::Display, [0, 1], true, FLIP, true),
        (Event::Display, [1, 0], false, BLANK_0, true),
        (Event::Display, [1, 1], false, BLANK_0, false),
        (Event::FlipTimer, [0, 1], false, BLANK | FLIP, false),
        (Event::FlipTimer, [0, 1], true, BLANK, false),
        (Event::FlipTimer, [0, 1], true, FLIP, true),
    ];
    let base = GpuCase {
        event: Event::Display,
        outputs: [0, 1],
        flip_waits: true,
        mask: FLIP,
        mode: 2,
        flip_check: false,
        timers: [None; 2],
        late: 0,
        mask_owned: false,
    };
    let refusal = |refused: bool| {
        if refused {
            Err(BEFORE_DISCONNECT.what)
        } else {
            Ok(0)
        }
    };
    for (event, outputs, flip_waits, mask, signals) in rows {
        let case = GpuCase {
            event,
            outputs,
            flip_waits,
            mask,
            ..base
        };
        let expected = (refusal(signals), Some(signals));
        assert_eq!(gpu_disconnect(case), expected, "{case:?}");
    }

    // In flip mode 3, the display event sets a timer, and the flip completes
    // at the first end of a timer of either head after the event: 1419 time
    // base ticks for each of two lines, with 40 guest ticks each.
    // Facts: `lv1.gpu.flips.function`, `lv1.gpu.flips.timer_length`.
    const TIMER: u64 = 2 * 1419 * 40;
    let timed = GpuCase { mode: 3, ..base };
    // Each row: how long after the event the timers of the heads end, how long
    // after it the call comes, whether the call is refused, and whether an
    // event signals.
    let rows = [
        ([None, None], 0, false, false),
        ([None, None], TIMER - 1, false, false),
        ([None, None], TIMER, true, true),
        // A timer that ends at the time of the event ends before it.
        ([Some(0), None], TIMER - 1, false, false),
        ([Some(10), None], 9, false, false),
        ([Some(10), None], 10, true, true),
        // The event sets the timer of head 1 again, and the refusal comes
        // although no event signals.
        ([None, Some(10)], 10, true, false),
    ];
    for (timers, late, refused, signals) in rows {
        let case = GpuCase {
            timers,
            late,
            ..timed
        };
        let expected = (refusal(refused), Some(signals));
        assert_eq!(gpu_disconnect(case), expected, "{case:?}");
    }
    let blank = GpuCase {
        mask: BLANK,
        ..timed
    };
    assert_eq!(gpu_disconnect(blank), (refusal(true), Some(true)));
    // The timer that the event sets ends before the timer of head 0, and it
    // completes the flip of head 0 too.
    // Facts: `lv1.gpu.flips.timer_end`.
    let both = GpuCase {
        mask: 1 << GPU_CAUSE_FLIP_COMPLETE,
        timers: [Some(TIMER + 1), None],
        late: TIMER,
        ..timed
    };
    assert_eq!(gpu_disconnect(both), (refusal(true), Some(true)));
    // The timer completes the flip of head 0, and head 1 has none.
    let idle = GpuCase {
        flip_waits: false,
        timers: [Some(10), None],
        late: 10,
        ..timed
    };
    assert_eq!(gpu_disconnect(idle), (refusal(false), Some(false)));
    // The flip of head 1 completes at the event, where no timer ends, so the
    // flip of head 0 still waits for its own.
    let waiting = GpuCase {
        mask: 1 << GPU_CAUSE_FLIP_COMPLETE,
        timers: [Some(10), None],
        ..base
    };
    assert_eq!(gpu_disconnect(waiting), (refusal(false), Some(false)));
    // The model refuses the event, so the flip counts as due.
    let checked = GpuCase {
        flip_check: true,
        ..timed
    };
    assert_eq!(gpu_disconnect(checked), (refusal(true), None));
    let owned = GpuCase {
        mask_owned: true,
        ..base
    };
    let no_value = "a word of a driver info block with a byte whose value a device owns";
    assert_eq!(gpu_disconnect(owned), (Err(no_value), None));
}

#[test]
fn a_mask_update_for_a_running_thread_gets_no_refusal_for_a_due_event() {
    let mut world = world(Event::SegmentStep, 0, false);
    world
        .hv
        .apply_change_unchecked(InterruptChange::ThreadWoken(1).into());
    // The call signals thread 1, whose registers this machine does not give.
    let refused = given(&mut world, DID_UPDATE_INTERRUPT_MASK, [1, 1, 0]);
    let no_registers =
        "an interprocessor interrupt to a thread whose unit gives no running registers";
    assert_eq!(refused, Err(no_registers));
}

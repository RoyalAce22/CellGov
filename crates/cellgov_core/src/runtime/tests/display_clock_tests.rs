//! The runtime fires lv1's display event at its guest time, and the event
//! wakes or interrupts the thread of the context's plug.

use cellgov_lv1::{
    EventReceivePort, GpuChange, GpuContext, GpuFlips, GpuOpen, GpuRegions, InterruptChange,
    IrqStateBitmapKey, IrqStateBitmapRegistration, StateChange, GPU_LV1_AREA_BASE,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_sync::ReservedLine;
use cellgov_time::GuestTicks;
use cellgov_trace::HostWriter;

use super::*;
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::UnsettledHostWrite;

#[path = "display_event_held_back_tests.rs"]
mod held_back;

#[path = "mask_stores_tests.rs"]
mod mask_stores;

const OUTLET: u64 = 28;

/// The time of the first event. A scripted step costs less.
const FIRST: GuestTicks = GuestTicks::new(1_000);

/// 1331330 time base ticks of 40 guest ticks each.
const PERIOD: u64 = 53_253_200;

fn key(thread: u8) -> IrqStateBitmapKey {
    IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread,
    }
}

/// The connection of the context's outlet to plug 9 of `thread`.
pub(super) fn outlet_on(thread: u8) -> InterruptChange {
    InterruptChange::OutletPlugConnect(EventReceivePort {
        id: OUTLET,
        connection: Some(key(thread)),
        plug: PLUG as u8,
    })
}

/// A runtime with a GPU context whose outlet is on plug 9 of thread 1. The
/// mask doubleword of thread 1 holds `mask`, and the first display event
/// comes at [`FIRST`].
pub(super) fn runtime_with_context(mask: u64) -> Runtime {
    let mut rt = runtime(mask);
    let interrupts = [
        InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
            key: key(1),
            lpar_address: BITMAP,
        }),
        InterruptChange::OutletConstructed(EventReceivePort::new(OUTLET)),
        outlet_on(1),
    ];
    let gpu = [
        GpuChange::Opened {
            open: GpuOpen { r3: 0 },
            regions: GpuRegions {
                local_memory: 0,
                lv1_area: 0,
                kept_area: 0,
                register_area: 0,
            },
        },
        GpuChange::ContextAllocated {
            slot: 0,
            context: GpuContext {
                memory_slot: 0,
                system_mode: 0x200,
            },
        },
        GpuChange::ContextOutletConstructed {
            slot: 0,
            outlet: OUTLET,
        },
        GpuChange::DisplayEventDue(Some(FIRST)),
    ];
    let changes = interrupts.into_iter().map(StateChange::from);
    for change in changes.chain(gpu.into_iter().map(StateChange::from)) {
        rt.hypervisor.apply_change_unchecked(change);
    }
    rt
}

#[path = "spu/spu_area_due_event_tests.rs"]
mod spu_area_due_event;

fn next_event(rt: &Runtime) -> Option<u64> {
    let gpu = rt.hypervisor().groups().gpu();
    gpu.next_display_event().map(GuestTicks::raw)
}

/// Moves the next display event to `tick`.
pub(super) fn set_due(rt: &mut Runtime, tick: u64) {
    let due = GpuChange::DisplayEventDue(Some(GuestTicks::new(tick)));
    rt.hypervisor.apply_change_unchecked(due.into());
}

/// Makes a flip of head 1 wait for a flip timer that ends at `tick`.
fn set_flip_timer(rt: &mut Runtime, tick: u64) {
    let mut flips = GpuFlips::default();
    flips.heads[1].waits_for_timer = true;
    flips.heads[1].timer = Some(GuestTicks::new(tick));
    let change = GpuChange::FlipsSet(flips);
    rt.hypervisor.apply_change_unchecked(change.into());
}

#[test]
fn the_end_of_a_flip_timer_comes_before_the_display_event_and_only_once() {
    // The end of a flip timer raises its cause with the same function as a
    // display event, so a thread that it wakes with a negative decrementer
    // returns with DEC = 0.
    // Facts: `lv1.gpu.interrupt_causes.cause_3`, `lv1.interrupt.pause_step.3`,
    // `lv1.dispatch.hrfid_return.decrementer_byte`.
    // Each row: the mask, the decrementer at time base 0, the interrupts
    // that the thread takes, the decrementer writes, and the time of the
    // display event after the run. The timer ends at time base 10.
    let rows = [
        (0, 9, 0, vec![], FIRST.raw() + PERIOD),
        (PLUG_BIT, 10, 1, vec![], FIRST.raw()),
        (PLUG_BIT, 9, 1, vec![(0, 400)], FIRST.raw()),
    ];
    for (mask, decrementer, interrupts, writes, next) in rows {
        let row = format!("mask {mask:#x}, decrementer {decrementer:#x}");
        let mut rt = runtime_with_context(mask);
        set_flip_timer(&mut rt, 400);
        let seen = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
        seen.borrow_mut().decrementer = decrementer;
        let mut step = rt.step().expect("the pause");
        rt.commit_step(&mut step).expect("commit");
        match rt.step() {
            Ok(woken) => {
                let cost = woken.result.consumed_cost.raw();
                assert_eq!(woken.time_after.raw(), 400 + cost, "{row}");
            }
            Err(end) => assert_eq!(end, StepError::AllBlocked, "{row}"),
        }
        assert_eq!(seen.borrow().interrupts, interrupts, "{row}");
        assert_eq!(seen.borrow().decrementer_writes, writes, "{row}");
        assert_eq!(next_event(&rt), Some(next), "{row}");
        let gpu = rt.hypervisor().groups().gpu();
        assert_eq!(gpu.flips().next_timer(), None, "{row}");
        let flip_done = gpu.controls()[&0].interrupt_causes & 1 << 4;
        assert_ne!(flip_done, 0, "{row}");
    }
}

#[test]
fn a_display_event_wakes_the_paused_thread_at_its_time() {
    // The decrementer ends no mode 1 pause. The raise of the event sends the
    // paused thread an interprocessor interrupt
    // [OFW-4.93 lv1 a:0x2C6680-0x2C66DC], whose entry sets the byte at +1830
    // for a negative decrementer [OFW-4.93 lv1 a:0x2C632C-0x2C6374]. The
    // `hrfid` return from the pause then leaves GT in CR0
    // [OFW-4.93 lv1 a:0x104C] and writes DEC = 0
    // [OFW-4.93 lv1 a:0x1094-0x109C].
    // Each row: the decrementer at time base 0, the decrementer writes, and
    // CR0 after the pause. The event comes at time base 25.
    let rows = [
        (25, vec![], CompareResult::Equal),
        (24, vec![(0, FIRST.raw())], CompareResult::Greater),
    ];
    for (decrementer, writes, cr0) in rows {
        let row = format!("decrementer {decrementer:#x}");
        let mut rt = runtime_with_context(PLUG_BIT);
        let seen = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
        seen.borrow_mut().decrementer = decrementer;
        assert!(rt.can_take_another_step(), "{row}");
        let mut step = rt.step().expect("the pause");
        rt.commit_step(&mut step).expect("commit");
        // The unit that ran last holds a reservation on the status doubleword.
        let line = ReservedLine::containing(BITMAP);
        rt.reservations_mut().insert_or_replace(step.unit, line);
        // The event is the only wake source.
        assert!(rt.can_take_another_step(), "{row}");
        let woken = rt.step().expect("the step after the wake");
        let cost = woken.result.consumed_cost.raw();
        assert_eq!(woken.time_after.raw(), FIRST.raw() + cost, "{row}");
        assert_eq!(next_event(&rt), Some(FIRST.raw() + PERIOD), "{row}");
        let seen = seen.borrow();
        assert_eq!(seen.interrupts, 1, "{row}");
        assert_eq!(seen.decrementer_writes, writes, "{row}");
        assert_eq!(seen.compare_fields[1], Some(hrfid_fields(cr0)), "{row}");
        let status = ByteRange::new(GuestAddr::new(BITMAP), 8).expect("the status doubleword");
        let landed = rt.memory.read(status).expect("the status bytes");
        assert_eq!(landed.as_ref(), PLUG_BIT.to_be_bytes(), "{row}");
        assert!(!rt.reservations().is_held_by(step.unit), "{row}");
        // The write is the hypervisor's: no unit made it.
        let writers: Vec<_> = (rt.observations().host_writes.iter())
            .map(|write| (write.writer, write.range.start().raw()))
            .collect();
        assert_eq!(writers, [(HostWriter::Hypervisor, BITMAP)], "{row}");
    }
}

/// [OFW-4.93 lv1 a:0x224CA4-0x224CB0] stores the time base of the interrupt.
#[test]
fn a_display_event_stores_no_time_base_earlier_than_one_a_unit_read() {
    // The low word of the time base of head 1, and the high word after the
    // field, in the block of slot 0.
    const LOW: u64 = GPU_LV1_AREA_BASE + 0x1114;
    const HIGH: u64 = GPU_LV1_AREA_BASE + 0x1134;
    // The event reads the block, so the runtime holds the GPU's memory.
    let mut rt = runtime_with_context(0);
    cellgov_lv1::install_gpu_memory(&mut rt.memory, "4.93").expect("the GPU's memory");
    set_due(&mut rt, 2);
    rt.time_base = 0x5_6789_ABCD;
    let never = Shared::default();
    register(&mut rt, 1, vec![Step::AwaitPause], Some(never));
    for _ in 0..4 {
        let mut step = rt.step().expect("a step");
        rt.commit_step(&mut step).expect("commit");
    }
    let stored = |at| {
        let range = ByteRange::new(GuestAddr::new(at), 4).expect("a word");
        rt.memory.read(range).expect("the block").to_vec()
    };
    assert_eq!(stored(HIGH), 5_u32.to_be_bytes());
    assert_eq!(stored(LOW), 0x6789_ABCD_u32.to_be_bytes());
}

#[test]
fn a_display_event_interrupts_the_running_thread_of_its_plug_once() {
    let mut rt = runtime_with_context(PLUG_BIT);
    set_due(&mut rt, 2);
    let never = Shared::default();
    let seen = register(&mut rt, 1, vec![Step::AwaitPause], Some(never));
    for _ in 0..4 {
        let mut step = rt.step().expect("a step");
        rt.commit_step(&mut step).expect("commit");
    }
    let seen = seen.borrow();
    assert_eq!(seen.raisers, [ExternalRaiser::Handler]);
    assert_eq!(seen.interrupts, 1);
}

#[test]
fn a_refused_display_event_stays_due_and_stops_the_run() {
    // Thread 0 registered no bitmap, so lv1's raise on its plug is refused.
    const NO_BITMAP: &str =
        "an event on a plug of a thread that registered no interrupt state bitmap";
    // The event comes in the time warp for the paused thread, and in a commit
    // for the running one.
    let rows = [
        ("paused", call(SEND_SC, PAUSE, &[0]), 1),
        ("running", Step::AwaitPause, 2),
    ];
    for (row, script, steps) in rows {
        let mut rt = runtime_with_context(PLUG_BIT);
        rt.hypervisor.apply_change_unchecked(outlet_on(0).into());
        set_due(&mut rt, 2);
        let never = Shared::default();
        register(&mut rt, 1, vec![script], Some(never));
        assert_eq!(run_to_error(&mut rt), StepError::HypercallRefused, "{row}");
        assert_eq!(rt.steps_taken(), steps, "{row}");
        let refusal = HypercallRefusal::DisplayEvent {
            outlet: OUTLET,
            what: cellgov_diag::Gap::not_modelled(cellgov_diag::System::Lv1, NO_BITMAP),
        };
        assert_eq!(rt.hypervisor().refusal(), Some(refusal), "{row}");
        assert_eq!(next_event(&rt), Some(2), "{row}");
    }
}

#[test]
fn a_due_display_event_does_not_fire_while_the_runtime_holds_a_stop() {
    // A DMA completion of the event's own tick can leave the stop.
    let mut rt = runtime_with_context(PLUG_BIT);
    register(&mut rt, 1, vec![], None);
    rt.time = FIRST;
    rt.unsettled_host_write = Some(UnsettledHostWrite {
        writer: HostWriter::DmaCompletion,
        space: AddressSpaceId::BOOT,
        addr: 0,
        register_file: 0,
        owners: 1,
    });
    rt.fire_display_event();
    assert_eq!(next_event(&rt), Some(FIRST.raw()));
    assert_eq!(rt.hypervisor().refusal(), None);
}

#[test]
fn a_masked_display_event_wakes_nobody_and_leaves_the_run_to_the_other_wakes() {
    // Each row: the decrementer deadlines of the pause, whether a flip in
    // mode 1 of head 1 waits for the first display event, the end of the run,
    // the count of display events, the decrementer writes and the causes.
    let deadline = FIRST.raw() + PERIOD + 5;
    let rows = [
        (vec![], false, StepError::AllBlocked, 1, vec![], 2),
        (
            vec![deadline],
            false,
            StepError::NoRunnableUnit,
            2,
            vec![(0, deadline)],
            2,
        ),
        // The first event sets a flip timer, so the run goes on to its end
        // and to the next event.
        (vec![], true, StepError::AllBlocked, 2, vec![], 2 | 1 << 4),
    ];
    for (deadlines, queued_flip, end, events, writes, causes) in rows {
        let mut rt = runtime_with_context(0);
        if queued_flip {
            let mut flips = GpuFlips::default();
            flips.heads[1].next = 0x1000;
            for change in [
                GpuChange::FlipModeSet { head: 1, mode: 1 },
                GpuChange::FlipsSet(flips),
            ] {
                rt.hypervisor.apply_change_unchecked(change.into());
            }
        }
        let seen = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[0])], None);
        seen.borrow_mut().decrementer_deadlines = deadlines;
        assert_eq!(run_to_error(&mut rt), end);
        let seen = seen.borrow();
        assert_eq!(seen.interrupts, 0, "{end:?}");
        assert_eq!(seen.decrementer_writes, writes, "{end:?}");
        let gpu = rt.hypervisor().groups().gpu();
        assert_eq!(gpu.controls()[&0].interrupt_causes, causes, "{end:?}");
        assert_eq!(gpu.flips().next_timer(), None, "{end:?}");
        let next = FIRST.raw() + events * PERIOD;
        assert_eq!(next_event(&rt), Some(next), "{end:?}");
    }
}

#[test]
fn the_fast_commit_path_fires_the_event_in_the_same_commit() {
    // A late event takes a tick behind the time of the second commit.
    let next_after_each_commit = |fast, set: fn(&mut Runtime, u64), late: bool| {
        let mut rt = runtime_with_context(0);
        rt.set_mode(RuntimeMode::FaultDriven);
        rt.set_trivial_commit_fast_path(fast);
        if !late {
            set(&mut rt, 2);
        }
        let never = Shared::default();
        register(&mut rt, 1, vec![Step::AwaitPause], Some(never));
        let mut seen = Vec::new();
        for commit in 0..4 {
            let mut step = rt.step().expect("a step");
            if late && commit == 1 {
                set(&mut rt, 1);
            }
            rt.commit_step(&mut step).expect("commit");
            let causes = rt.hypervisor().groups().gpu().controls()[&0].interrupt_causes;
            seen.push((rt.time().raw(), next_event(&rt), causes));
        }
        seen
    };
    // Each row: what comes, and the cause that it raises.
    let sets: [fn(&mut Runtime, u64); 2] = [set_due, set_flip_timer];
    for (set, cause) in sets.into_iter().zip([1, 4]) {
        for late in [false, true] {
            let slow = next_after_each_commit(false, set, late);
            let fired = slow.iter().any(|&(_, _, causes)| causes == 1 << cause);
            assert!(fired, "cause {cause}, late {late}: {slow:?}");
            let fast = next_after_each_commit(true, set, late);
            assert_eq!(fast, slow, "cause {cause}, late {late}");
        }
    }
}

//! The runtime fires lv1's display event at its guest time, and the event
//! wakes or interrupts the thread of the context's plug.

use cellgov_lv1::{
    EventReceivePort, GpuChange, GpuContext, GpuOpen, GpuRegions, InterruptChange,
    IrqStateBitmapKey, IrqStateBitmapRegistration, StateChange,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_sync::ReservedLine;
use cellgov_time::GuestTicks;
use cellgov_trace::HostWriter;

use super::*;
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::UnsettledHostWrite;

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
fn outlet_on(thread: u8) -> InterruptChange {
    InterruptChange::OutletPlugConnect(EventReceivePort {
        id: OUTLET,
        connection: Some(key(thread)),
        plug: PLUG as u8,
    })
}

/// A runtime with a GPU context whose outlet is on plug 9 of thread 1. The
/// mask doubleword of thread 1 holds `mask`, and the first display event
/// comes at [`FIRST`].
fn runtime_with_context(mask: u64) -> Runtime {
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

fn next_event(rt: &Runtime) -> Option<u64> {
    let gpu = rt.hypervisor().groups().gpu();
    gpu.next_display_event().map(GuestTicks::raw)
}

/// Moves the next display event to `tick`.
fn set_due(rt: &mut Runtime, tick: u64) {
    let due = GpuChange::DisplayEventDue(Some(GuestTicks::new(tick)));
    rt.hypervisor.apply_change_unchecked(due.into());
}

#[test]
fn a_display_event_wakes_the_paused_thread_at_its_time() {
    let mut rt = runtime_with_context(PLUG_BIT);
    let seen = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[0])], None);
    assert!(rt.can_take_another_step());
    let mut step = rt.step().expect("the pause");
    rt.commit_step(&mut step).expect("commit");
    // The unit that ran last holds a reservation on the status doubleword.
    let line = ReservedLine::containing(BITMAP);
    rt.reservations_mut().insert_or_replace(step.unit, line);
    // The event is the only wake source.
    assert!(rt.can_take_another_step());
    let woken = rt.step().expect("the step after the wake");
    let cost = woken.result.consumed_cost.raw();
    assert_eq!(woken.time_after.raw(), FIRST.raw() + cost);
    assert_eq!(next_event(&rt), Some(FIRST.raw() + PERIOD));
    assert_eq!(seen.borrow().interrupts, 1);
    let status = ByteRange::new(GuestAddr::new(BITMAP), 8).expect("the status doubleword");
    let landed = rt.memory.read(status).expect("the status bytes");
    assert_eq!(landed.as_ref(), PLUG_BIT.to_be_bytes());
    assert!(!rt.reservations().is_held_by(step.unit));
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
            what: NO_BITMAP,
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
    // Each row: the decrementer deadlines of the pause, the end of the run,
    // the count of display events and the decrementer writes.
    let deadline = FIRST.raw() + PERIOD + 5;
    let rows = [
        (vec![], StepError::AllBlocked, 1, vec![]),
        (
            vec![deadline],
            StepError::NoRunnableUnit,
            2,
            vec![(0, deadline)],
        ),
    ];
    for (deadlines, end, events, writes) in rows {
        let mut rt = runtime_with_context(0);
        let seen = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[0])], None);
        seen.borrow_mut().decrementer_deadlines = deadlines;
        assert_eq!(run_to_error(&mut rt), end);
        let seen = seen.borrow();
        assert_eq!(seen.interrupts, 0, "{end:?}");
        assert_eq!(seen.decrementer_writes, writes, "{end:?}");
        let control = &rt.hypervisor().groups().gpu().controls()[&0];
        assert_eq!(control.interrupt_causes, 2, "{end:?}: the cause of head 1");
        let next = FIRST.raw() + events * PERIOD;
        assert_eq!(next_event(&rt), Some(next), "{end:?}");
    }
}

#[test]
fn the_fast_commit_path_fires_the_event_in_the_same_commit() {
    let next_after_each_commit = |fast| {
        let mut rt = runtime_with_context(0);
        rt.set_mode(RuntimeMode::FaultDriven);
        rt.set_trivial_commit_fast_path(fast);
        set_due(&mut rt, 2);
        let never = Shared::default();
        register(&mut rt, 1, vec![Step::AwaitPause], Some(never));
        let mut seen = Vec::new();
        for _ in 0..4 {
            let mut step = rt.step().expect("a step");
            rt.commit_step(&mut step).expect("commit");
            seen.push((rt.time().raw(), next_event(&rt)));
        }
        seen
    };
    let slow = next_after_each_commit(false);
    let fired = |&(_, next): &(u64, Option<u64>)| next == Some(2 + PERIOD);
    assert!(slow.iter().any(fired), "{slow:?}");
    assert_eq!(next_after_each_commit(true), slow);
}

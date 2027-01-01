//! The order of the events that are due at one tick.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_lv1::{
    DeviceBusChange, GpuChange, GpuContext, GpuOpen, GpuRegions, SectorBytes, StorageChange,
    StorageDevicePort, StorageRequest, StorageRequestKind,
};
use cellgov_time::GuestTicks;
use cellgov_trace::{TraceReader, TraceRecord};

use super::*;

#[path = "segment_landing_tests.rs"]
mod segment_landing;

const GPU_OUTLET: u64 = 28;

/// The devices of the two disk requests, in the order of their tags. The
/// buffer of each one is [`BUFFERS`] at the same index, and its port id is
/// [`DEVICE_PORTS`] at the same index.
const DEVICES: [u64; 2] = [3, 4];
const DEVICE_PORTS: [u64; 2] = [29, 30];
const BUFFERS: [u64; 2] = [0x1_8000, 0x1_9000];

/// The source and the destination of the transfer.
const PUT: [u64; 2] = [0x1_A000, 0x1_B000];

/// The first plug of the status doubleword `index`.
fn plug_of(index: u64) -> u64 {
    index * 64
}

/// Puts the GPU context's outlet on doubleword 1 of thread 1, and the ports
/// of the two devices on the doublewords 2 and 3.
fn connect(rt: &mut Runtime) {
    let key = IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 1,
    };
    let on = |id, index| EventReceivePort {
        id,
        connection: Some(key),
        plug: plug_of(index) as u8,
    };
    let mut changes: Vec<StateChange> = vec![
        InterruptChange::OutletPlugConnect(on(GPU_OUTLET, 1)).into(),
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
                system_mode: 0x200,
            },
        }
        .into(),
        GpuChange::ContextOutletConstructed {
            slot: 0,
            outlet: GPU_OUTLET,
        }
        .into(),
    ];
    for ((device, port), index) in DEVICES.into_iter().zip(DEVICE_PORTS).zip(2..) {
        changes.push(InterruptChange::PlugConnect(on(port, index)).into());
        let port = StorageDevicePort { device, port };
        changes.push(DeviceBusChange::StorageDevicePortConnected(port).into());
        let source = Arc::new(SectorBytes(vec![0xA5; 512]));
        rt.set_sector_source(device, 2, source);
    }
    for change in changes {
        rt.hypervisor.apply_change_unchecked(change);
    }
}

/// Makes a transfer, a display event and the two disk requests due at
/// `tick`.
fn make_due(rt: &mut Runtime, tick: GuestTicks, issuer: UnitId) {
    make_due_with_disks(rt, tick, issuer, DEVICES.len());
}

/// [`make_due`] with the disk requests of the first `disks` devices.
fn make_due_with_disks(rt: &mut Runtime, tick: GuestTicks, issuer: UnitId, disks: usize) {
    let mut changes: Vec<StateChange> = vec![GpuChange::DisplayEventDue(Some(tick)).into()];
    for ((device, buffer), tag) in DEVICES.into_iter().zip(BUFFERS).zip(0..).take(disks) {
        let request = StorageRequest {
            kind: StorageRequestKind::Read,
            device,
            tag,
            region: 2,
            start: 0,
            count: 1,
            // The kernel sets flag bit 2 for the flash device only.
            flags: if device == 4 { 4 } else { 0 },
            buffer,
            due: tick,
            completion: None,
            caller: issuer,
            pc: 0,
        };
        changes.push(StorageChange::DeviceRequested(request).into());
    }
    for change in changes {
        rt.hypervisor.apply_change_unchecked(change);
    }
    let [from, to] =
        PUT.map(|address| ByteRange::new(GuestAddr::new(address), 8).expect("a doubleword"));
    let put = DmaRequest::new(DmaDirection::Put, from, to, issuer).expect("a put");
    rt.dma_queue.enqueue(DmaCompletion::new(put, tick), None);
}

#[test]
fn a_decrementer_wake_comes_after_the_transfer_and_each_external_interrupt_of_its_tick() {
    // lv1 drains the external interrupts before it tests the decrementer. The
    // return of the paused thread then raises the interrupt and writes DEC = 0.
    // Facts: `lv1.dispatch.interrupt_order.external_first`,
    // `lv1.dispatch.interrupt_order.decrementer_byte_first`,
    // `lv1.dispatch.interrupt_order.pause_return`.
    //
    // Each row: the event whose plug the mask holds, the index of its status
    // doubleword, whether a flip timer also ends at the tick, and the ticks
    // from the tick to the decrementer's deadline. The end of the flip timer
    // takes the pass of the display event, so the display event and the wake
    // wait for a second pass. That row has no disk request, because a disk
    // request also holds the wake back. A deadline after the tick gives no
    // DEC write.
    let rows = [
        ("segment step", 0, false, 0),
        ("display event", 1, false, 0),
        ("display event behind a flip timer", 1, true, 0),
        ("display event before the deadline", 1, false, 1_000),
        ("first disk completion", 2, false, 0),
        ("second disk completion", 3, false, 0),
    ];
    for (row, unmasked, flip_timer, early) in rows {
        let mut rt = request_runtime(Some(Arc::new(Inverts)));
        connect(&mut rt);
        for index in 0..4 {
            let plug = if index == 0 { PLUG } else { plug_of(index) };
            let mask = if index == unmasked {
                1u64 << (63 - plug % 64)
            } else {
                0
            };
            let at = GuestAddr::new(BITMAP + IRQ_MASK_OFFSET + index * 8);
            let range = ByteRange::new(at, 8).expect("a mask doubleword");
            rt.memory
                .apply_commit(range, &mask.to_be_bytes())
                .expect("the mask");
        }
        // The issuer of the transfer finishes before the transfer lands.
        let (issuer, _) = spawn(&mut rt, 0, vec![], None, KERNEL_MSR, 0);
        let script = vec![start(), call(SEND_SC, PAUSE, &[0])];
        let seen = register(&mut rt, 1, script, None);
        let mut tick = None;
        while seen.borrow().pauses == 0 {
            let mut step = rt.step().expect("a step before the pause");
            rt.commit_step(&mut step).expect("commit");
            if let (None, Some(due)) = (tick, rt.next_event_time()) {
                tick = Some(due);
                // DEC reads no negative value at the tick.
                seen.borrow_mut().decrementer = u32::MAX >> 1;
                seen.borrow_mut().decrementer_deadlines = vec![due.raw() + early];
            }
        }
        let tick = tick.expect("the step of the request");
        let disks = if flip_timer { 0 } else { DEVICES.len() };
        make_due_with_disks(&mut rt, tick, issuer, disks);
        if flip_timer {
            let mut flips = cellgov_lv1::GpuFlips::default();
            flips.heads[1].timer = Some(tick);
            rt.hypervisor
                .apply_change_unchecked(GpuChange::FlipsSet(flips).into());
        }

        let (transfers, wakes) = rt.fire_due_events(tick);

        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        assert_eq!((transfers.len(), wakes.len()), (1, 0), "{row}");
        // The step also writes the shadow page of the SPE, above the main
        // memory.
        let writes: Vec<u64> = (rt.observations().host_writes.iter())
            .map(|write| write.range.start().raw())
            .filter(|&at| at < 0x37_0000)
            .collect();
        // The transfer comes first. CellGov chose the order of the three
        // interrupts, and no source gives it.
        let landed = [
            PUT[1],
            BITMAP,
            BITMAP + 8,
            BUFFERS[0],
            BITMAP + 16,
            BUFFERS[1],
            BITMAP + 24,
        ];
        let count = if flip_timer { 3 } else { landed.len() };
        assert_eq!(writes, landed[..count], "{row}");
        assert_eq!(
            seen.borrow().raisers.first(),
            Some(&ExternalRaiser::Return),
            "{row}"
        );
        let dec_writes = [(0, tick.raw())];
        let expected = if early == 0 { &dec_writes[..] } else { &[] };
        assert_eq!(seen.borrow().decrementer_writes, expected, "{row}");
        let mut step = rt.step().expect("the step after the wake");
        rt.commit_step(&mut step).expect("commit");
        let seen = seen.borrow();
        // The CR0 of the return names a due decrementer.
        if early == 0 {
            let fields = seen.compare_fields.last();
            let both = hrfid_fields(CompareResult::Greater);
            assert_eq!(fields, Some(&Some(both)), "{row}");
        }
        let registers = seen.writes.last().expect("the registers of the return");
        assert!(
            registers.ends_with(&[(11, VECTOR), (12, RAISED_MSR)]),
            "{row}: {registers:x?}"
        );
    }
}

#[test]
fn a_decrementer_wake_still_fires_once_after_the_masked_interrupts_of_its_tick() {
    // The mask holds no plug of the display event or of the two devices, so
    // none of them wakes the thread, and its decrementer wake ends the pause.
    let mut rt = request_runtime(None);
    connect(&mut rt);
    let (issuer, _) = spawn(&mut rt, 0, vec![], None, KERNEL_MSR, 0);
    let seen = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[0])], None);
    let tick = GuestTicks::new(1_000);
    seen.borrow_mut().decrementer = u32::MAX >> 1;
    seen.borrow_mut().decrementer_deadlines = vec![tick.raw()];
    while seen.borrow().pauses == 0 {
        let mut step = rt.step().expect("a step before the pause");
        rt.commit_step(&mut step).expect("commit");
    }
    make_due(&mut rt, tick, issuer);

    let (transfers, wakes) = rt.fire_due_events(tick);

    assert_eq!(rt.hypervisor().refusal(), None);
    assert_eq!((transfers.len(), wakes.len()), (1, 1));
    assert_eq!(rt.next_unit_event_time(), None);
    let seen = seen.borrow();
    assert!(seen.raisers.is_empty());
    assert_eq!(seen.decrementer_writes, [(0, tick.raw())]);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(
    expected = "65536 firing passes at tick 1000 left these events due: a DMA completion, a timer wake, the end of a flip timer, a storage completion, a display event, a kept hypervisor input"
)]
fn the_firing_passes_at_one_tick_end_with_the_names_of_the_events_still_due() {
    use crate::runtime::unit_clocks::PASSES_AT_ONE_TICK;
    use crate::timer_queue::TimerWakeKind;

    let mut rt = request_runtime(None);
    connect(&mut rt);
    let tick = GuestTicks::new(1_000);
    let issuer = UnitId::new(7);
    make_due(&mut rt, tick, issuer);
    let _ = rt
        .timer_wakes
        .insert(tick, issuer, TimerWakeKind::UnitEvent);
    let mut flips = cellgov_lv1::GpuFlips::default();
    flips.heads[1].timer = Some(tick);
    rt.hypervisor
        .apply_change_unchecked(GpuChange::FlipsSet(flips).into());
    rt.held_inputs
        .keep_spu_interrupts(issuer, tick, vec![(SPE, 2)]);
    // A panic at the last permitted pass would name tick 1001, which the
    // expected message does not.
    rt.assert_passes_end(GuestTicks::new(1_001), PASSES_AT_ONE_TICK);
    rt.assert_passes_end(tick, PASSES_AT_ONE_TICK + 1);
}

#[test]
fn a_pass_that_a_refusal_ends_before_its_wakes_still_traces_its_invariant_breaks() {
    // The run holds no unit 7, so the get lands nowhere and logs a break. No
    // source gives the sectors, so the disk request refuses and stays due.
    let mut rt = request_runtime(None);
    let tick = GuestTicks::new(1_000);
    let issuer = UnitId::new(7);
    make_due(&mut rt, tick, issuer);
    let [from, to] =
        [PUT[0], 0x40].map(|at| ByteRange::new(GuestAddr::new(at), 8).expect("a doubleword"));
    let get = DmaRequest::new(DmaDirection::Get, from, to, issuer).expect("a get");
    rt.dma_queue.enqueue(DmaCompletion::new(get, tick), None);

    rt.fire_due_events(tick);

    // The refusal is the disk's, and no other event's.
    assert!(rt.hypervisor().missing_sectors().is_some());
    let breaks = TraceReader::new(rt.trace().bytes())
        .map(|record| record.expect("a record"))
        .filter(|record| matches!(record, TraceRecord::HostInvariantBreak { .. }))
        .count();
    assert_eq!(breaks, 1);
    let taken = &rt.observations().invariant_breaks;
    let units: Vec<_> = taken.iter().map(|taken| taken.unit).collect();
    assert_eq!(units, [None], "a device event serves no unit's call");
}

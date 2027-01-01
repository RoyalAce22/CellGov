use super::fixture::*;
use super::*;
use crate::group::interrupt::bitmap::StatusShadowWrite;
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::pause::PausedThread;
use crate::group::interrupt::InterruptChange;
use crate::interprocessor::RunningThread;
use cellgov_mem::{
    DmaView, DmaWindow, DmaWindowChange, RegisterChange, RegisterStore, RegisterWord,
};

fn no_store(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn never_settles(_: &mut [RegisterWord], _: &RegisterChange<'_>) -> bool {
    false
}

fn entry(
    device: &DeviceInterrupt,
    groups: &GroupStates,
    storage: &GuestMemory,
    msrs: &SavedMsrs,
    running: &RunningThreads,
) -> Result<Option<(DeviceInterruptAnswer, Vec<StateChange>)>, HypercallRefusal> {
    device_entry(device, Some("4.93"), groups, storage, msrs, running)
}

fn shadow_raised() -> StateChange {
    InterruptChange::StatusShadow(StatusShadowWrite {
        key: key(),
        index: 0,
        value: PLUG_BIT,
    })
    .into()
}

#[test]
fn a_high_line_sets_the_pending_byte_raises_the_plug_bit_and_wakes_the_paused_thread() {
    // A firmware whose logical PPE id no table gives makes no shadow test on
    // the return. The DEC = 0 write does not depend on that id.
    //
    // A return that writes DEC = 0 leaves GT in CR0
    // [OFW-4.93 lv1 a:0x102C-0x107C].
    //
    // The return writes DEC = 0 for the decrementer interrupt that lv1 took in
    // the pause. It does so also when the decrementer reads positive again at
    // the wake, 2^31 time base counts after the expiry
    // [OFW-4.93 lv1 a:0x2C632C-0x2C637C].
    let gt = Some(crate::Compare::Greater);
    let wake: u64 = 0x9000_0000;
    let rows = [
        (Some("4.93"), None, Some(DELIVERY), false, None),
        (Some("4.93"), Some(wake + 1), Some(DELIVERY), false, None),
        (Some("4.93"), Some(wake), Some(DELIVERY), true, gt),
        (
            Some("4.93"),
            Some(wake - (1 << 31)),
            Some(DELIVERY),
            true,
            gt,
        ),
        (None, Some(wake + 1), None, false, None),
        (None, Some(wake - (1 << 31)), None, true, gt),
    ];
    for (firmware, decrementer_expiry, external, clears_decrementer, cr0) in rows {
        let expiry = decrementer_expiry.unwrap_or(wake + 1);
        let decrementer = expiry.wrapping_sub(wake + 1) as u32;
        let paused_registers = RunningThread {
            pc: 0x8000_0000_0000_1000,
            msr: KERNEL_MSR,
            decrementer,
            time_base: wake,
            tick: TICK,
        };
        let pause = InterruptChange::ThreadPaused(PausedThread {
            thread: 1,
            decrementer_wakes: false,
            decrementer_expiry,
        });
        let event = device_entry(
            &device(Line::High),
            firmware,
            &bound(&[connected(), pause]),
            &storage(PLUG_BIT),
            &SavedMsrs([None, Some(KERNEL_MSR)]),
            &RunningThreads([None, Some(paused_registers)]),
        );
        let resume = ThreadResume {
            thread: 1,
            external,
            clears_decrementer,
        };
        assert_eq!(resume.cr0(), cr0, "expiry {decrementer_expiry:#x?}");
        let answer = DeviceInterruptAnswer {
            effects: vec![status_write()],
            resumed: vec![resume],
            interrupted: vec![],
        };
        let changes = vec![
            InterruptChange::EventPending(OUTLET).into(),
            shadow_raised(),
            InterruptChange::ThreadWoken(1).into(),
        ];
        assert_eq!(
            event,
            Ok(Some((answer, changes))),
            "{firmware:?} expiry {decrementer_expiry:#x?}"
        );
    }
}

#[test]
fn a_high_line_signals_a_running_plug_thread_which_takes_the_interrupt() {
    let groups = bound(&[connected()]);
    let running = RunningThreads([
        None,
        Some(RunningThread {
            pc: 0x8000_0000_0000_1000,
            msr: KERNEL_MSR,
            decrementer: 0x1000,
            time_base: 0,
            tick: TICK,
        }),
    ]);
    let event = entry(
        &device(Line::High),
        &groups,
        &storage(PLUG_BIT),
        &SavedMsrs::default(),
        &running,
    );
    let answer = DeviceInterruptAnswer {
        effects: vec![status_write()],
        resumed: vec![],
        interrupted: vec![ThreadInterrupt {
            thread: 1,
            external: Some(DELIVERY),
            clears_decrementer: false,
        }],
    };
    let changes = vec![
        InterruptChange::EventPending(OUTLET).into(),
        shadow_raised(),
        InterruptChange::ThreadSignalled(1).into(),
    ];
    assert_eq!(event, Ok(Some((answer, changes))));
}

#[test]
fn a_high_line_on_an_unconnected_outlet_sets_only_the_pending_byte() {
    let event = entry(
        &device(Line::High),
        &bound(&[]),
        &storage(PLUG_BIT),
        &SavedMsrs::default(),
        &RunningThreads::default(),
    );
    let answer = DeviceInterruptAnswer {
        effects: vec![],
        resumed: vec![],
        interrupted: vec![],
    };
    let changes = vec![InterruptChange::EventPending(OUTLET).into()];
    assert_eq!(event, Ok(Some((answer, changes))));
}

#[test]
fn a_low_line_changes_nothing() {
    let event = entry(
        &device(Line::Low),
        &bound(&[connected(), paused()]),
        &storage(PLUG_BIT),
        &SavedMsrs([None, Some(KERNEL_MSR)]),
        &RunningThreads::default(),
    );
    assert_eq!(event, Ok(None));
}

#[test]
fn every_line_of_an_interrupt_with_no_bound_outlet_is_dropped_with_no_refusal() {
    let mut groups = GroupStates::default();
    groups.apply(InterruptChange::OutletConstructed(EventReceivePort::new(OUTLET)).into());
    for line in [Line::Low, Line::High, Line::Unknown] {
        let event = entry(
            &device(line),
            &groups,
            &storage(PLUG_BIT),
            &SavedMsrs::default(),
            &RunningThreads::default(),
        );
        assert_eq!(event, Ok(None), "{line:?}");
    }
}

#[test]
fn an_unknown_line_on_a_bound_outlet_is_a_refusal_that_names_the_interrupt() {
    let event = entry(
        &device(Line::Unknown),
        &bound(&[connected()]),
        &storage(PLUG_BIT),
        &SavedMsrs::default(),
        &RunningThreads::default(),
    );
    assert_eq!(
        event,
        Err(HypercallRefusal::DeviceInterrupt {
            interrupt: INTERRUPT,
            what: unmodelled(UNKNOWN_LINE),
        })
    );
}

#[test]
fn any_line_on_an_outlet_whose_pending_byte_is_set_changes_nothing() {
    let groups = bound(&[connected(), InterruptChange::EventPending(OUTLET)]);
    for line in [Line::High, Line::Unknown] {
        let event = entry(
            &device(line),
            &groups,
            &storage(PLUG_BIT),
            &SavedMsrs::default(),
            &RunningThreads::default(),
        );
        assert_eq!(event, Ok(None), "{line:?}");
    }
}

#[test]
fn a_raise_that_the_model_does_not_cover_is_a_device_interrupt_refusal() {
    // A running plug thread with no running registers.
    let event = entry(
        &device(Line::High),
        &bound(&[connected()]),
        &storage(PLUG_BIT),
        &SavedMsrs::default(),
        &RunningThreads::default(),
    );
    assert_eq!(
        event,
        Err(HypercallRefusal::DeviceInterrupt {
            interrupt: INTERRUPT,
            what: unmodelled(
                "an interprocessor interrupt to a thread whose unit gives no running registers"
            ),
        })
    );
}

#[test]
fn a_refusal_of_the_event_is_a_device_interrupt_refusal_that_names_the_interrupt() {
    let event = entry(
        &device(Line::High),
        &bound(&[connected(), paused()]),
        &GuestMemory::new(0x100),
        &SavedMsrs([None, Some(KERNEL_MSR)]),
        &RunningThreads::default(),
    );
    assert_eq!(
        event,
        Err(HypercallRefusal::DeviceInterrupt {
            interrupt: INTERRUPT,
            what: unmodelled(
                "an event on a plug whose status and mask doublewords CellGov holds no storage for",
            ),
        })
    );
}

#[test]
fn a_signal_at_a_firmware_with_no_logical_ppe_id_is_a_refusal() {
    let running = RunningThreads([
        None,
        Some(RunningThread {
            pc: 0x8000_0000_0000_1000,
            msr: KERNEL_MSR,
            decrementer: 0x1000,
            time_base: 0,
            tick: TICK,
        }),
    ]);
    let event = device_entry(
        &device(Line::High),
        None,
        &bound(&[connected()]),
        &storage(PLUG_BIT),
        &SavedMsrs::default(),
        &running,
    );
    assert_eq!(
        event,
        Err(HypercallRefusal::DeviceInterrupt {
            interrupt: INTERRUPT,
            what: unmodelled(
                "an interprocessor interrupt at a firmware whose logical PPE id no table gives"
            ),
        })
    );
}

#[test]
fn a_wake_at_a_firmware_with_no_logical_ppe_id_resumes_the_thread_with_no_external_interrupt() {
    let event = device_entry(
        &device(Line::High),
        None,
        &bound(&[connected(), paused()]),
        &storage(PLUG_BIT),
        &SavedMsrs([None, Some(KERNEL_MSR)]),
        &RunningThreads::default(),
    );
    let answer = DeviceInterruptAnswer {
        effects: vec![status_write()],
        resumed: vec![ThreadResume {
            thread: 1,
            external: None,
            clears_decrementer: false,
        }],
        interrupted: vec![],
    };
    let changes = vec![
        InterruptChange::EventPending(OUTLET).into(),
        shadow_raised(),
        InterruptChange::ThreadWoken(1).into(),
    ];
    assert_eq!(event, Ok(Some((answer, changes))));
}

#[test]
fn a_status_write_that_a_device_register_file_cannot_settle_is_a_device_interrupt_refusal() {
    const DEVICE_WORD: u64 = 0x0100_0000;
    let mut storage = storage(PLUG_BIT);
    storage
        .apply_dma_window_change(DmaWindowChange::Map(DmaWindow {
            bus: 1,
            device: 1,
            bus_address: 0xC000_0000,
            real: THREAD_1_BITMAP,
            length: 0x1000,
        }))
        .expect("the window over the bitmap");
    storage
        .declare_unmodelled(DEVICE_WORD, 0x1000)
        .expect("the device page");
    storage
        .declare_registers_with_record(
            &[(DEVICE_WORD, RegisterWord::UNKNOWN)],
            0,
            no_store,
            Some(never_settles),
        )
        .expect("the register file");
    let event = entry(
        &device(Line::High),
        &bound(&[connected(), paused()]),
        &storage,
        &SavedMsrs([None, Some(KERNEL_MSR)]),
        &RunningThreads::default(),
    );
    assert_eq!(
        event,
        Err(HypercallRefusal::DeviceInterrupt {
            interrupt: INTERRUPT,
            what: unmodelled("a memory write that a device register file cannot settle"),
        })
    );
}

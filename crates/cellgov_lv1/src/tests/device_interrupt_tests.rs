use super::fixture::*;
use super::*;
use crate::group::interrupt::bitmap::StatusShadowWrite;
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::InterruptChange;
use crate::interprocessor::RunningThread;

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
    let groups = bound(&[connected(), paused()]);
    let msrs = SavedMsrs([None, Some(KERNEL_MSR)]);
    let event = entry(
        &device(Line::High),
        &groups,
        &storage(PLUG_BIT),
        &msrs,
        &RunningThreads::default(),
    );
    let answer = DeviceInterruptAnswer {
        effects: vec![status_write()],
        resumed: vec![ThreadResume {
            thread: 1,
            external: Some(DELIVERY),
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
fn a_high_line_signals_a_running_plug_thread_which_takes_the_interrupt() {
    let groups = bound(&[connected()]);
    let running = RunningThreads([
        None,
        Some(RunningThread {
            pc: 0x8000_0000_0000_1000,
            msr: KERNEL_MSR,
            decrementer: 0x1000,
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
            what: UNKNOWN_LINE,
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
            what: "an interprocessor interrupt to a thread whose unit gives no running registers",
        })
    );
}

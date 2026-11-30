use super::*;
use crate::device_interrupt::fixture::*;
use cellgov_mem::Line;

fn hypervisor(groups: GroupStates) -> Hypervisor {
    Hypervisor {
        firmware: Some("4.93".to_string()),
        groups,
        ..Hypervisor::default()
    }
}

#[test]
fn a_raised_device_interrupt_applies_its_changes_and_a_second_raise_finds_the_byte_pending() {
    let mut hv = hypervisor(bound(&[connected(), paused()]));
    let msrs = SavedMsrs([None, Some(KERNEL_MSR)]);
    let storage = storage(PLUG_BIT);
    let running = RunningThreads::default();
    let first = hv.raise_device_interrupt(&device(Line::High), &storage, &msrs, &running);
    assert_eq!(
        first.map(|answer| answer.map(|answer| answer.effects)),
        Ok(Some(vec![status_write()]))
    );
    let interrupt = hv.groups().interrupt();
    assert!(interrupt.ports().is_pending(OUTLET));
    assert_eq!(interrupt.bitmaps().shadow(key())[0], PLUG_BIT);
    assert_eq!(interrupt.paused().thread(1), None);
    assert_eq!(
        hv.raise_device_interrupt(&device(Line::High), &storage, &msrs, &running),
        Ok(None)
    );
    assert_eq!(hv.refusal(), None);
}

#[test]
fn a_device_interrupt_refusal_is_kept_as_the_first_refusal_and_changes_no_state() {
    let mut hv = hypervisor(bound(&[connected()]));
    let before = hv.groups().clone();
    let refused = hv.raise_device_interrupt(
        &device(Line::Unknown),
        &storage(PLUG_BIT),
        &SavedMsrs::default(),
        &RunningThreads::default(),
    );
    let refusal = HypercallRefusal::DeviceInterrupt {
        interrupt: INTERRUPT,
        what: UNKNOWN_LINE,
    };
    assert_eq!(refused, Err(refusal));
    assert_eq!(hv.refusal(), Some(refusal));
    assert_eq!(hv.groups(), &before);
}

#[test]
fn a_dropped_device_interrupt_keeps_no_refusal_and_changes_no_state() {
    let mut hv = hypervisor(GroupStates::default());
    let dropped = hv.raise_device_interrupt(
        &device(Line::High),
        &storage(PLUG_BIT),
        &SavedMsrs::default(),
        &RunningThreads::default(),
    );
    assert_eq!(dropped, Ok(None));
    assert_eq!(hv.refusal(), None);
    assert_eq!(hv.groups(), &GroupStates::default());
}

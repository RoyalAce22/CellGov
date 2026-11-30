use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

use super::*;
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::{LogicalSpe, SpeChange};
use crate::group::state::StateChange;
use crate::state::Hypervisor;

/// The vas id that the console capture `tests/micro/lv2_vas_boot_record`
/// reads from the 4.93 kernel's record of its boot address space.
const BOOT_VAS_ID: u64 = 2;

/// The call the 4.93 kernel makes
/// [OFW-4.93 lv2_kernel a:0x800000000005dcc0-0x800000000005dcf4]: r3 = 0,
/// two page sizes, shifts 16 and 20.
fn kernel_call() -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[1] = KERNEL_PAGE_SIZE_COUNT;
    inputs[2] = KERNEL_PAGE_SHIFTS;
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONSTRUCT_VIRTUAL_ADDRESS_SPACE,
        inputs,
        pc: 0x8000_0000_0005_dcf4,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(9),
    }
}

/// A 4.93 hypervisor that holds the object that `change` constructs.
fn holding(change: impl Into<StateChange>) -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.apply_change_unchecked(change.into());
    hv
}

/// A 4.93 hypervisor that holds a port with the id `id`.
fn holding_port(id: u64) -> Hypervisor {
    holding(InterruptChange::PortConstructed(EventReceivePort::new(id)))
}

/// A 4.93 hypervisor that holds an irq outlet with the id `id`.
fn holding_outlet(id: u64) -> Hypervisor {
    holding(InterruptChange::OutletConstructed(EventReceivePort::new(
        id,
    )))
}

/// A 4.93 hypervisor that holds a logical SPE with the spe id `id`.
fn holding_spe(id: u64) -> Hypervisor {
    holding(SpeChange::Constructed(LogicalSpe {
        id,
        spe_type: 0,
        vas_id: 0,
        area: 0,
        shadow: 0,
        shadow_real: 0,
    }))
}

/// Checks that the kernel's construction at `hv` refuses because an object
/// holds the boot vas id, and that the hypervisor keeps no address space.
fn assert_refused_as_held(mut hv: Hypervisor) {
    let r = kernel_call();
    assert_eq!(
        hv.dispatch(&r),
        refuse(
            &r,
            "an address space construction whose boot vas id an object already holds, so lv1 would give it another id"
        )
    );
    assert!(hv.groups().memory().spaces().spaces().is_empty());
}

#[test]
fn a_construction_while_a_port_holds_the_boot_vas_id_is_refused_and_keeps_no_address_space() {
    assert_refused_as_held(holding_port(BOOT_VAS_ID));
}

#[test]
fn a_construction_while_an_outlet_holds_the_boot_vas_id_is_refused_and_keeps_no_address_space() {
    assert_refused_as_held(holding_outlet(BOOT_VAS_ID));
}

#[test]
fn a_construction_while_an_spe_holds_the_boot_vas_id_is_refused_and_keeps_no_address_space() {
    assert_refused_as_held(holding_spe(BOOT_VAS_ID));
}

#[test]
fn a_construction_while_a_port_holds_another_id_gets_the_boot_vas_id() {
    let mut hv = holding_port(BOOT_VAS_ID + 1);
    let HypercallDisposition::Answered(answer) = hv.dispatch(&kernel_call()) else {
        panic!("refused");
    };
    assert_eq!(
        answer.outputs().map(|outputs| outputs[0]),
        Some(BOOT_VAS_ID)
    );
    assert!(hv.groups().memory().spaces().space(BOOT_VAS_ID).is_some());
}

#[test]
fn the_kernel_boot_space_helper_is_the_address_space_that_the_kernel_call_constructs() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let HypercallDisposition::Answered(_) = hv.dispatch(&kernel_call()) else {
        panic!("refused");
    };
    assert_eq!(
        hv.groups().memory().spaces().space(BOOT_VAS_ID),
        Some(&kernel_boot_space(BOOT_VAS_ID))
    );
}

//! Hypercall 120 sent through the hypervisor, so the handler reads the
//! port, binding and logical SPE states that the hypervisor's group states
//! hold.

use super::tests::{boot_ports, boot_spes, refused, request, LOWER_FREE};
use super::*;
use crate::group::spe::SpeChange;
use crate::Hypervisor;

const INTERRUPT: u64 = 16;

const OUTLET: u64 = 30;

/// The 4.93 hypervisor that holds the kernel's boot ports and outlets and
/// the outlets of the calls for interrupt ids 10 and 11 (ids 28 and 29),
/// and no logical SPE.
fn holding_ports() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.hold_boot_address_space();
    hv.set_firmware("4.93");
    let ports = boot_ports();
    for port in ports.ports().values() {
        hv.apply_change_unchecked(InterruptChange::PortConstructed(*port).into());
    }
    let below = [28, 29].map(EventReceivePort::new);
    for outlet in ports.outlets().values().chain(&below) {
        hv.apply_change_unchecked(InterruptChange::OutletConstructed(*outlet).into());
    }
    hv
}

/// [`holding_ports`] with the kernel's boot SPE.
fn booted() -> Hypervisor {
    let mut hv = holding_ports();
    for spe in boot_spes().spes().values() {
        hv.apply_change_unchecked(SpeChange::Constructed(*spe).into());
    }
    hv
}

#[test]
fn a_hypervisor_that_holds_the_boot_objects_answers_the_call_and_keeps_the_outlet_and_its_binding()
{
    let mut hv = booted();
    let before = hv.sync_term();
    let r = request(INTERRUPT);
    let HypercallDisposition::Answered(answer) = hv.dispatch(&r) else {
        panic!("the call is refused: {:?}", hv.refusal());
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(answer.outputs(), Some([OUTLET, 0, 0, 0, 0, 0, 0]));
    assert_eq!(hv.refusal(), None);
    assert!(hv.event_receive_ports().outlet(OUTLET).is_some());
    assert_eq!(
        hv.groups().interrupt().bindings().outlet(INTERRUPT),
        Some(OUTLET)
    );
    assert_ne!(hv.sync_term(), before);
}

#[test]
fn a_hypervisor_that_holds_no_logical_spe_refuses_the_call_while_the_spe_s_id_is_free() {
    let mut hv = holding_ports();
    let r = request(INTERRUPT);
    assert_eq!(hv.dispatch(&r), refused(&r, LOWER_FREE));
    assert_eq!(hv.groups().interrupt().bindings().outlet(INTERRUPT), None);
}

#[test]
fn a_second_call_for_the_bound_interrupt_id_is_a_refusal_that_the_hypervisor_keeps() {
    let mut hv = booted();
    let r = request(INTERRUPT);
    assert!(matches!(hv.dispatch(&r), HypercallDisposition::Answered(_)));
    let again = hv.dispatch(&r);
    let refusal = HypercallRefusal::UnmodelledInput {
        number: CONSTRUCT_IO_IRQ_OUTLET,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(
            "an io irq outlet call for an interrupt id that an outlet is already bound to",
        ),
    };
    assert_eq!(again, HypercallDisposition::Refused(refusal));
    assert_eq!(hv.refusal(), Some(refusal));
}

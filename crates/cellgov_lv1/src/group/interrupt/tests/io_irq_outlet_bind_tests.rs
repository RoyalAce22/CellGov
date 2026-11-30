use cellgov_mem::GuestMemory;

use super::tests::{boot_ports, boot_spes, constructed, refused, request};
use super::*;
use crate::group::interrupt::InterruptGroupState;
use crate::group::state::GroupStates;
use crate::request::CallerTranslation;

const BOUND: &str = "an io irq outlet call for an interrupt id that an outlet is already bound to";

/// The 4.93 row of interrupt 16 gives outlet 30 (`GAME_OS_IO_IRQ_OUTLETS`),
/// and the boot state holds every lower id.
const INTERRUPT: u64 = 16;

const OUTLET: u64 = 30;

fn ports_below_30() -> EventReceivePortState {
    let mut ports = boot_ports();
    for id in [28, 29] {
        ports.construct_outlet(EventReceivePort::new(id));
    }
    ports
}

#[test]
fn a_constructed_outlet_is_bound_to_the_interrupt_id_of_the_call() {
    let r = request(INTERRUPT);
    let disposition = construct_and_bind(
        &r,
        Some("4.93"),
        &ports_below_30(),
        &IoIrqBindingState::default(),
        &boot_spes(),
    );
    let HypercallDisposition::Answered(mut expected) = constructed(OUTLET) else {
        unreachable!()
    };
    expected.push_change(InterruptChange::OutletBound(IoIrqBinding {
        interrupt: INTERRUPT,
        outlet: OUTLET,
    }));
    assert_eq!(disposition, HypercallDisposition::Answered(expected));
}

#[test]
fn a_call_for_an_interrupt_id_that_an_outlet_is_bound_to_is_a_refusal() {
    let mut bindings = IoIrqBindingState::default();
    bindings.bind(IoIrqBinding {
        interrupt: INTERRUPT,
        outlet: 40,
    });
    let r = request(INTERRUPT);
    assert_eq!(
        construct_and_bind(&r, Some("4.93"), &ports_below_30(), &bindings, &boot_spes()),
        refused(&r, BOUND)
    );
}

#[test]
fn a_dispatched_call_reads_the_bindings_that_the_group_states_hold() {
    let mut groups = GroupStates::default();
    groups.apply(
        InterruptChange::OutletBound(IoIrqBinding {
            interrupt: INTERRUPT,
            outlet: 40,
        })
        .into(),
    );
    let r = request(INTERRUPT);
    assert_eq!(
        crate::handlers::answer(
            &r,
            CallerTranslation::Loads,
            Some("4.93"),
            &groups,
            &GuestMemory::new(0),
        ),
        refused(&r, BOUND)
    );
}

#[test]
fn a_call_that_constructs_no_outlet_binds_nothing() {
    let r = request(64);
    let disposition = construct_and_bind(
        &r,
        Some("4.93"),
        &ports_below_30(),
        &IoIrqBindingState::default(),
        &boot_spes(),
    );
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("{disposition:?}")
    };
    assert_eq!(answer.changes, vec![]);
}

#[test]
fn the_hypervisor_keeps_the_binding_of_a_dispatched_call() {
    let mut state = InterruptGroupState::default();
    state.apply(InterruptChange::OutletBound(IoIrqBinding {
        interrupt: INTERRUPT,
        outlet: OUTLET,
    }));
    assert_eq!(state.bindings().outlet(INTERRUPT), Some(OUTLET));
    assert_eq!(state.bindings().outlet(INTERRUPT + 1), None);
}

#[test]
fn each_binding_field_moves_the_interrupt_group_hash() {
    let hash = |bindings: &[IoIrqBinding]| {
        let mut state = InterruptGroupState::default();
        for &binding in bindings {
            state.apply(InterruptChange::OutletBound(binding));
        }
        state.sync_term()
    };
    let binding = |interrupt, outlet| IoIrqBinding { interrupt, outlet };
    let base = hash(&[binding(INTERRUPT, OUTLET)]);
    assert_ne!(hash(&[]), base);
    assert_ne!(hash(&[binding(INTERRUPT + 1, OUTLET)]), base);
    assert_ne!(hash(&[binding(INTERRUPT, OUTLET + 1)]), base);
    assert_eq!(hash(&[binding(INTERRUPT, OUTLET)]), base);
}

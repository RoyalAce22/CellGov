use std::sync::OnceLock;

use super::*;
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::interrupt::object_table::BOOT_GPU_OUTLETS;
use crate::group::memory::address_space::{
    kernel_boot_space, AddressSpaceChange, AddressSpaceState,
};
use crate::group::spe::{LogicalSpe, LogicalSpeState};
use crate::{answered_numbers, Hypervisor};
use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::event_port::game_os_port_calls;
use cellgov_ps3_abi::lv1::io_irq_outlet::{GAME_OS_IO_IRQ_OUTLETS, PORT_SETUP_SC};
use cellgov_ps3_abi::lv1::spe::GAME_OS_SPE_CALLS;
use cellgov_ps3_abi::lv1::uart::GAME_OS_VIRTUAL_UART_IRQ_CALLS;
use cellgov_time::GuestTicks;

const NO_ID: &str =
    "an io irq outlet call with an unknown outlet id for its address and interrupt id";

const HELD: &str = "an io irq outlet call whose outlet id the hypervisor already holds";

pub(super) const LOWER_FREE: &str =
    "an io irq outlet call while a lower object id is free, so lv1 would give it that id";

pub(super) fn request_at(pc: u64, interrupt: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[0] = interrupt;
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONSTRUCT_IO_IRQ_OUTLET,
        inputs,
        pc,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(50_006),
        time_base: 0,
    }
}

pub(super) fn request(interrupt: u64) -> HypercallRequest {
    request_at(PORT_SETUP_SC, interrupt)
}

pub(super) fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: CONSTRUCT_IO_IRQ_OUTLET,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(what),
    })
}

fn rows_4_93() -> Vec<(u64, u64)> {
    GAME_OS_IO_IRQ_OUTLETS
        .iter()
        .find(|calls| calls.firmware == "4.93")
        .expect("the 4.93 rows")
        .outlets
        .iter()
        .map(|call| (call.interrupt, call.id))
        .collect()
}

/// The 4.93 kernel's ports, its boot SPE's outlets, the virtual UART's
/// outlet and the GPU open's outlets, with their boot ids.
pub(super) fn boot_ports() -> EventReceivePortState {
    let mut ports = EventReceivePortState::default();
    for call in game_os_port_calls("4.93").expect("the 4.93 port calls") {
        ports.construct(EventReceivePort::new(call.id));
    }
    let outlets = GAME_OS_SPE_CALLS[0].calls[0].outlets;
    let uart = GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet;
    for id in outlets.into_iter().chain([uart]).chain(BOOT_GPU_OUTLETS) {
        ports.construct_outlet(EventReceivePort::new(id));
    }
    ports
}

/// A state that holds the 4.93 kernel's boot SPE, with its captured id.
pub(super) fn boot_spes() -> LogicalSpeState {
    let mut spes = LogicalSpeState::default();
    spes.construct(LogicalSpe {
        id: GAME_OS_SPE_CALLS[0].calls[0].id,
        spe_type: 1,
        vas_id: 2,
        area: 0x0000_4c00_0028_0000,
        shadow: 0x0000_3000_0000_6000,
        shadow_real: 0x1100_0000,
    });
    spes
}

/// The object table of `ports`, `spes` and the 4.93 kernel's boot address
/// space.
pub(super) fn table<'a>(
    ports: &'a EventReceivePortState,
    spes: &'a LogicalSpeState,
) -> ObjectTable<'a> {
    static SPACES: OnceLock<AddressSpaceState> = OnceLock::new();
    let spaces = SPACES.get_or_init(|| {
        let mut spaces = AddressSpaceState::default();
        spaces.apply(AddressSpaceChange::Constructed(kernel_boot_space(2)));
        spaces
    });
    ObjectTable {
        ports,
        spes,
        spaces,
    }
}

pub(super) fn constructed(id: u64) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [id]);
    answer.push_change(InterruptChange::OutletConstructed(EventReceivePort::new(
        id,
    )));
    HypercallDisposition::Answered(answer)
}

#[test]
fn an_interrupt_id_above_63_gets_lv1s_no_entry_with_r3_marked_and_r4_to_r10_cleared() {
    let ports = EventReceivePortState::default();
    let spes = LogicalSpeState::default();
    for interrupt in [64, 0xFF, 0x1_0000_0000, u64::MAX] {
        let r = request(interrupt);
        assert_eq!(
            construct_outlet(&r, Some("4.93"), table(&ports, &spes)),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(
                IO_IRQ_OUTLET_ID_R3,
                [0; 7]
            )),
            "{interrupt:#x}"
        );
    }
}

#[test]
fn each_captured_interrupt_id_gets_r3_0_its_outlet_id_in_r4_and_carries_the_new_outlet() {
    let mut ports = boot_ports();
    let spes = boot_spes();
    let rows = rows_4_93();
    assert_eq!(rows.len(), 4);
    for (interrupt, id) in rows {
        let r = request(interrupt);
        let answer = construct_outlet(&r, Some("4.93"), table(&ports, &spes));
        assert_eq!(answer, constructed(id), "{interrupt}");
        let HypercallDisposition::Answered(answer) = answer else {
            unreachable!()
        };
        assert_eq!(answer.r3, 0, "{interrupt}");
        assert_eq!(
            answer.outputs(),
            Some([id, 0, 0, 0, 0, 0, 0]),
            "{interrupt}"
        );
        ports.construct_outlet(EventReceivePort::new(id));
    }
}

#[test]
fn an_uncaptured_interrupt_id_up_to_63_or_another_sc_is_a_refusal_that_names_the_unsourced_id() {
    let ports = boot_ports();
    let spes = boot_spes();
    for interrupt in [0, 5, 12, 17, 46, 63] {
        let r = request(interrupt);
        assert_eq!(
            construct_outlet(&r, Some("4.93"), table(&ports, &spes)),
            refused(&r, NO_ID),
            "{interrupt:#x}"
        );
    }
    let r = request_at(PORT_SETUP_SC + 4, 10);
    assert_eq!(
        construct_outlet(&r, Some("4.93"), table(&ports, &spes)),
        refused(&r, NO_ID)
    );
}

#[test]
fn a_captured_id_that_the_hypervisor_holds_as_a_port_or_an_outlet_is_a_refusal() {
    let spes = boot_spes();
    let mut as_port = boot_ports();
    as_port.construct(EventReceivePort::new(28));
    let mut as_outlet = boot_ports();
    as_outlet.construct_outlet(EventReceivePort::new(28));
    let r = request(10);
    for ports in [as_port, as_outlet] {
        assert_eq!(
            construct_outlet(&r, Some("4.93"), table(&ports, &spes)),
            refused(&r, HELD)
        );
    }
    let mut other = boot_ports();
    other.construct_outlet(EventReceivePort::new(29));
    assert_eq!(
        construct_outlet(&r, Some("4.93"), table(&other, &spes)),
        constructed(28)
    );
}

#[test]
fn a_captured_call_while_a_lower_captured_id_is_free_is_a_refusal() {
    let spes = boot_spes();
    let rows = rows_4_93();
    assert_eq!(rows.len(), 4);
    let (last_interrupt, last_id) = rows[rows.len() - 1];
    for (free, _) in rows.iter().enumerate().take(rows.len() - 1) {
        let mut ports = boot_ports();
        for (held, &(_, id)) in rows.iter().enumerate().take(rows.len() - 1) {
            if held != free {
                ports.construct_outlet(EventReceivePort::new(id));
            }
        }
        let r = request(last_interrupt);
        assert_eq!(
            construct_outlet(&r, Some("4.93"), table(&ports, &spes)),
            refused(&r, LOWER_FREE),
            "row {free} free"
        );
    }
    let mut ports = boot_ports();
    ports.construct(EventReceivePort::new(rows[0].1));
    for &(_, id) in &rows[1..rows.len() - 1] {
        ports.construct_outlet(EventReceivePort::new(id));
    }
    let r = request(last_interrupt);
    assert_eq!(
        construct_outlet(&r, Some("4.93"), table(&ports, &spes)),
        constructed(last_id)
    );
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_a_refusal_before_the_id_check() {
    let ports = EventReceivePortState::default();
    let spes = LogicalSpeState::default();
    for interrupt in [0x0A, 64] {
        let r = request(interrupt);
        for firmware in [None, Some("4.92")] {
            assert_eq!(
                construct_outlet(&r, firmware, table(&ports, &spes)),
                refused(
                    &r,
                    "an io irq outlet call at a firmware whose lv1 handler is not read"
                ),
                "{interrupt:#x} {firmware:?}"
            );
        }
    }
}

#[test]
fn a_dispatched_call_changes_no_state_for_an_id_above_63_and_keeps_no_outlet_while_the_lower_ids_are_free(
) {
    assert!(answered_numbers().contains(&CONSTRUCT_IO_IRQ_OUTLET));
    let storage = GuestMemory::new(0x1000);
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let before = hv.clone();
    let r = request(64);
    assert_eq!(
        hv.dispatch_with(&r, &storage),
        HypercallDisposition::Answered(HypercallAnswer::lv1_status(IO_IRQ_OUTLET_ID_R3, [0; 7]))
    );
    assert_eq!(hv, before);
    let r = request(10);
    assert_eq!(hv.dispatch_with(&r, &storage), refused(&r, LOWER_FREE));
    assert!(hv.groups().interrupt().ports().outlets().is_empty());
}

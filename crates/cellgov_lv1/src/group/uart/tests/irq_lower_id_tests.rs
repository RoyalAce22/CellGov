use super::*;
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::interrupt::object_table::support::{
    boot_objects_below, boot_space_and_ports, BootObjects,
};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::uart::GAME_OS_VIRTUAL_UART_IRQ_CALLS;
use cellgov_time::GuestTicks;

const LOWER_FREE: &str =
    "a virtual UART interrupt call while a lower object id is free, so lv1 would give it that id";

/// The kernel's bitmap: +0x28 of its virtual UART record, which the
/// capture `lv2_vuart_irq_outlet` places at 0x800000000037dc40.
const KERNEL_BITMAP: u64 = 0x0037_dc68;

/// The 4.93 kernel's call.
fn request() -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[0] = KERNEL_BITMAP;
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONFIGURE_VIRTUAL_UART_IRQ,
        inputs,
        pc: GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].sc,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(26_389),
    }
}

fn configure(r: &HypercallRequest, objects: ObjectTable<'_>) -> HypercallDisposition {
    configure_irq(
        r,
        Some("4.93"),
        &IrqState {
            uart: &UartState::default(),
            objects,
            storage: &GuestMemory::new(0x0038_0000),
        },
    )
}

fn refused(r: &HypercallRequest) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: CONFIGURE_VIRTUAL_UART_IRQ,
        unit: r.unit,
        pc: r.pc,
        what: LOWER_FREE,
    })
}

#[test]
fn the_kernels_call_on_a_fresh_hypervisor_is_a_lower_free_refusal() {
    let r = request();
    assert_eq!(
        configure(&r, boot_space_and_ports(&EventReceivePortState::default())),
        refused(&r)
    );
}

#[test]
fn the_kernels_call_while_one_boot_id_below_its_outlet_is_free_is_a_lower_free_refusal() {
    let outlet = GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet;
    let boot = boot_objects_below(outlet);
    let r = request();
    assert!(matches!(
        configure(&r, boot.table()),
        HypercallDisposition::Answered(_)
    ));
    let ids: Vec<u64> = (3..outlet).collect();
    let mut held: Vec<u64> = boot
        .ports
        .ports()
        .keys()
        .chain(boot.ports.outlets().keys())
        .chain(boot.spes.spes().keys())
        .copied()
        .collect();
    held.sort_unstable();
    assert_eq!(held, ids, "each id below the outlet has one holder");
    for free in ids {
        let mut objects = BootObjects {
            spaces: boot.spaces.clone(),
            ..BootObjects::default()
        };
        for (&id, port) in boot.ports.ports() {
            if id != free {
                objects.ports.construct(*port);
            }
        }
        for (&id, outlet) in boot.ports.outlets() {
            if id != free {
                objects.ports.construct_outlet(*outlet);
            }
        }
        if boot.spes.spe(free).is_none() {
            objects.spes = boot.spes.clone();
        }
        assert_eq!(
            configure(&r, objects.table()),
            refused(&r),
            "id {free} free"
        );
    }
}

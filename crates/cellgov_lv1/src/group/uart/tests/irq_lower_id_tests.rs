use super::*;
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::interrupt::object_table::support::{
    boot_objects_below, boot_space_and_ports, BootObjects,
};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::uart::GAME_OS_VIRTUAL_UART_IRQ_CALLS;
use cellgov_time::GuestTicks;

const LOWER_FREE: &str =
    "a virtual UART interrupt call while a lower object id is free, so lv1 would give it that id";

/// The kernel's bitmap: +0x28 of its virtual UART record, which the
/// capture `lv2_vuart_irq_outlet` places at 0x800000000037dc40.
const KERNEL_BITMAP: u64 = 0x0037_dc68;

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
        time_base: 0,
    }
}

fn configure(r: &HypercallRequest, objects: ObjectTable<'_>) -> HypercallDisposition {
    configure_irq(
        r,
        Some("4.93"),
        &IrqState {
            uart: &UartState::default(),
            objects,
            memory: &MemoryState::default(),
            storage: &GuestMemory::new(0x0038_0000),
        },
    )
}

fn refused(r: &HypercallRequest) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: CONFIGURE_VIRTUAL_UART_IRQ,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(LOWER_FREE),
    })
}

#[test]
fn the_kernels_call_with_only_the_boot_address_space_held_is_a_lower_free_refusal() {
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

const RELEASED: &str =
    "a virtual UART interrupt call at or above a released object id, which lv1 frees at an unknown time";

fn refused_released(r: &HypercallRequest) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: CONFIGURE_VIRTUAL_UART_IRQ,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(RELEASED),
    })
}

#[test]
fn a_released_id_at_or_below_the_outlet_id_is_a_released_refusal() {
    let outlet = GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet;
    let boot = boot_objects_below(outlet);
    let r = request();
    let ports: Vec<u64> = boot.ports.ports().keys().copied().collect();
    let outlets: Vec<u64> = boot.ports.outlets().keys().copied().collect();
    assert!(!ports.is_empty() && !outlets.is_empty());
    for id in &ports {
        let mut objects = boot.clone();
        objects.ports.destruct_port(*id);
        assert_eq!(
            configure(&r, objects.table()),
            refused_released(&r),
            "port {id} released"
        );
    }
    for id in &outlets {
        let mut objects = boot.clone();
        objects.ports.destruct_outlet(*id);
        assert_eq!(
            configure(&r, objects.table()),
            refused_released(&r),
            "outlet {id} released"
        );
    }
    let mut at = boot.clone();
    at.ports.construct_outlet(EventReceivePort::new(outlet));
    at.ports.destruct_outlet(outlet);
    assert_eq!(
        configure(&r, at.table()),
        refused_released(&r),
        "at {outlet}"
    );
}

#[test]
fn a_released_id_above_the_outlet_id_leaves_the_call_answered() {
    let outlet = GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet;
    let mut objects = boot_objects_below(outlet);
    objects
        .ports
        .construct_outlet(EventReceivePort::new(outlet + 1));
    objects.ports.destruct_outlet(outlet + 1);
    assert!(objects.ports.is_released(outlet + 1));
    assert!(matches!(
        configure(&request(), objects.table()),
        HypercallDisposition::Answered(_)
    ));
}

#[test]
fn the_kernels_call_is_a_lower_free_refusal_while_only_the_boot_address_space_is_missing() {
    let outlet = GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet;
    let boot = boot_objects_below(outlet);
    let r = request();
    let vas_id = game_os_boot_vas_id("4.93").expect("the 4.93 boot vas id");
    assert!(boot.spaces.space(vas_id).is_some());
    let objects = BootObjects {
        spaces: Default::default(),
        ..boot
    };
    assert_eq!(configure(&r, objects.table()), refused(&r));
}

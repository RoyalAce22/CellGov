//! Hypercall 121, and the released id it leaves for the calls that take
//! an id from the partition's object table.

use std::sync::OnceLock;

use super::tests::{boot_ports, boot_spes, request, table};
use super::*;
use crate::group::gpu::GpuChange;
use crate::group::interrupt::bitmap::{
    IrqStateBitmapKey, IrqStateBitmapRegistration, IrqStateBitmapState, StatusShadowWrite,
};
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::memory::address_space::AddressSpaceState;
use crate::group::spe::{LogicalSpeState, SpeChange};
use crate::group::uart::{UartChange, VirtualUartIrq};
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::spe::game_os_spe_by_id;
use cellgov_ps3_abi::lv1::uart::GAME_OS_VIRTUAL_UART_IRQ_CALLS;
use cellgov_time::GuestTicks;

/// The `sc` of the kernel's port teardown for an interrupt object of type
/// 1 [OFW-4.93 lv2_kernel a:0x800000000009639C].
const TEARDOWN_SC: u64 = 0x8000_0000_0009_639C;

/// The interrupt id of the 4.93 kernel's third call, and its captured
/// outlet id.
const INTERRUPT: u64 = 16;
const OUTLET: u64 = 30;

const KEY: IrqStateBitmapKey = IrqStateBitmapKey {
    ppe_id: 1,
    thread: 0,
};

fn destruct(id: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[0] = id;
    HypercallRequest {
        unit: UnitId::new(1),
        number: DESTRUCT_IO_IRQ_OUTLET,
        inputs,
        pc: TEARDOWN_SC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

fn destruct_refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: DESTRUCT_IO_IRQ_OUTLET,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(what),
    })
}

fn no_entry() -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(
        IO_IRQ_OUTLET_DESTRUCT_NO_ENTRY_R3,
        [],
    ))
}

/// The 4.93 hypervisor that holds the kernel's boot address space, ports,
/// outlets and SPE, and the outlets 28 and 29. The kernel's call for the
/// interrupt id 16 bound the outlet 30 in it.
fn bound() -> Hypervisor {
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
    for spe in boot_spes().spes().values() {
        hv.apply_change_unchecked(SpeChange::Constructed(*spe).into());
    }
    let answer = hv.dispatch(&request(INTERRUPT));
    assert!(
        matches!(
            answer,
            HypercallDisposition::Answered(HypercallAnswer { r3: 0, .. })
        ),
        "{:?}",
        hv.refusal()
    );
    hv
}

/// The plug state of `ports`, `bitmaps` and `storage`, with no address
/// space and no logical SPE.
fn state<'a>(
    ports: &'a EventReceivePortState,
    bitmaps: &'a IrqStateBitmapState,
    storage: &'a GuestMemory,
) -> PlugState<'a> {
    static SPACES: OnceLock<AddressSpaceState> = OnceLock::new();
    static SPES: OnceLock<LogicalSpeState> = OnceLock::new();
    PlugState {
        spaces: SPACES.get_or_init(AddressSpaceState::default),
        spes: SPES.get_or_init(LogicalSpeState::default),
        bitmaps,
        ports,
        storage,
    }
}

#[test]
fn the_hypervisor_destroys_the_outlet_removes_its_binding_and_keeps_its_id_released() {
    let mut hv = bound();
    let before = hv.sync_term();
    let answer = hv.dispatch(&destruct(OUTLET));
    let mut expected = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    expected.push_change(InterruptChange::OutletUnbound(IoIrqBinding {
        interrupt: INTERRUPT,
        outlet: OUTLET,
    }));
    expected.push_change(InterruptChange::OutletDestructed(OUTLET));
    assert_eq!(answer, HypercallDisposition::Answered(expected));
    assert_eq!(hv.refusal(), None);
    assert_eq!(hv.event_receive_ports().outlet(OUTLET), None);
    assert!(hv.event_receive_ports().is_released(OUTLET));
    assert_eq!(hv.groups().interrupt().bindings().outlet(INTERRUPT), None);
    assert_ne!(hv.sync_term(), before);
}

#[test]
fn a_released_id_gets_no_entry_with_r3_marked_and_changes_nothing() {
    let mut hv = bound();
    assert!(matches!(
        hv.dispatch(&destruct(OUTLET)),
        HypercallDisposition::Answered(HypercallAnswer { r3: 0, .. })
    ));
    let before = hv.sync_term();
    assert_eq!(hv.dispatch(&destruct(OUTLET)), no_entry());
    assert_eq!(hv.sync_term(), before);
}

#[test]
fn a_port_a_logical_spe_and_an_address_space_get_no_entry_and_change_nothing() {
    // A port fails the check of +136, and a logical SPE and an address
    // space fail the class check; see
    // [`cellgov_ps3_abi::lv1::io_irq_outlet`].
    let mut hv = bound();
    let before = hv.sync_term();
    let port = *hv
        .event_receive_ports()
        .ports()
        .keys()
        .next()
        .expect("a boot port");
    let spe = *boot_spes().spes().keys().next().expect("the boot SPE");
    for id in [port, spe, 2] {
        assert_eq!(hv.dispatch(&destruct(id)), no_entry(), "id {id}");
    }
    assert_eq!(hv.sync_term(), before);
    assert_eq!(hv.refusal(), None);
}

#[test]
fn each_irq_outlet_of_a_logical_spe_gets_no_entry_and_changes_nothing() {
    // Each irq outlet of a logical SPE holds 0 or the word of another TOC
    // slot at +136. It fails the handler's check of +136; see
    // [`destruct_outlet`].
    let mut hv = bound();
    let before = hv.sync_term();
    let spe = boot_spes()
        .spes()
        .values()
        .next()
        .copied()
        .expect("the boot SPE");
    let outlets = game_os_spe_by_id("4.93", spe.id)
        .expect("the boot SPE's call")
        .outlets;
    assert_eq!(outlets.len(), 3);
    for id in outlets {
        assert!(hv.event_receive_ports().outlet(id).is_some(), "id {id}");
        assert_eq!(hv.dispatch(&destruct(id)), no_entry(), "id {id}");
        assert!(hv.event_receive_ports().outlet(id).is_some(), "id {id}");
    }
    assert_eq!(hv.sync_term(), before);
    assert_eq!(hv.refusal(), None);
}

#[test]
fn an_outlet_with_no_binding_and_an_id_with_no_object_are_refused() {
    let mut hv = bound();
    let r = destruct(28);
    assert_eq!(
        hv.dispatch(&r),
        destruct_refused(
            &r,
            "an io irq outlet destruct of an outlet that construct_io_irq_outlet did not construct"
        )
    );
    let r = destruct(OUTLET + 1);
    assert_eq!(
        hv.dispatch(&r),
        destruct_refused(
            &r,
            "an io irq outlet destruct whose outlet id names no object CellGov holds"
        )
    );
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let ports = EventReceivePortState::default();
    let bitmaps = IrqStateBitmapState::default();
    let bindings = IoIrqBindingState::default();
    let r = destruct(OUTLET);
    for firmware in [None, Some("4.92"), Some("3.55")] {
        assert_eq!(
            destruct_outlet(
                &r,
                firmware,
                &state(&ports, &bitmaps, &GuestMemory::new(0x1000)),
                &bindings,
                &[]
            ),
            destruct_refused(
                &r,
                "an io irq outlet destruct at a firmware whose lv1 handler is not read"
            ),
            "{firmware:?}"
        );
    }
}

#[test]
fn a_connected_outlet_has_its_plug_bit_cleared_between_the_unbind_and_the_destroy() {
    // lv1 clears the plug's bit through the function
    // [OFW-4.93 lv1 a:0x2C3794] after the unbind and before it clears the
    // object table's slot [OFW-4.93 lv1 a:0x2DFF3C-0x2E00DC].
    let mut ports = EventReceivePortState::default();
    ports.construct_outlet(EventReceivePort {
        id: OUTLET,
        connection: Some(KEY),
        plug: 70,
    });
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.write_shadow(StatusShadowWrite {
        key: KEY,
        index: 1,
        value: 0x8200_0000_0000_0000,
    });
    let mut bindings = IoIrqBindingState::default();
    let binding = IoIrqBinding {
        interrupt: INTERRUPT,
        outlet: OUTLET,
    };
    bindings.bind(binding);
    let mut expected = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    expected.push_change(InterruptChange::OutletUnbound(binding));
    expected.push_change(InterruptChange::StatusShadow(StatusShadowWrite {
        key: KEY,
        index: 1,
        value: 0x8000_0000_0000_0000,
    }));
    expected.push_change(InterruptChange::OutletDestructed(OUTLET));
    assert_eq!(
        destruct_outlet(
            &destruct(OUTLET),
            Some("4.93"),
            &state(&ports, &bitmaps, &GuestMemory::new(0x1000)),
            &bindings,
            &[]
        ),
        HypercallDisposition::Answered(expected)
    );
}

#[test]
fn a_construct_for_the_unbound_interrupt_id_is_refused_while_its_old_id_is_released() {
    let mut hv = bound();
    assert!(matches!(
        hv.dispatch(&destruct(OUTLET)),
        HypercallDisposition::Answered(HypercallAnswer { r3: 0, .. })
    ));
    let r = request(INTERRUPT);
    assert_eq!(
        hv.dispatch(&r),
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: CONSTRUCT_IO_IRQ_OUTLET,
            unit: r.unit,
            pc: r.pc,
            what: unmodelled("an io irq outlet call at or above a released object id, which lv1 frees at an unknown time"),
        })
    );
}

#[test]
fn a_released_id_at_or_below_the_captured_id_gives_released_and_a_held_captured_id_below_it_gives_held(
) {
    let mut ports = boot_ports();
    for outlet in [28, 29, OUTLET] {
        ports.construct_outlet(EventReceivePort::new(outlet));
    }
    ports.destruct_outlet(OUTLET);
    let spes = boot_spes();
    let table = table(&ports, &spes);
    for captured in [OUTLET, OUTLET + 1] {
        assert_eq!(
            table.check_captured("4.93", captured),
            Err(CapturedIdRefusal::Released),
            "{captured}"
        );
    }
    assert_eq!(
        table.check_captured("4.93", 3),
        Err(CapturedIdRefusal::Held)
    );
}

#[test]
fn a_destroyed_outlet_leaves_a_hash_term_for_its_released_id_that_differs_by_id() {
    let mut released = EventReceivePortState::default();
    released.construct_outlet(EventReceivePort::new(OUTLET));
    released.destruct_outlet(OUTLET);
    assert_eq!(released.outlets().len(), 0);
    assert_ne!(
        released.sync_term(),
        EventReceivePortState::default().sync_term()
    );
    let mut other = EventReceivePortState::default();
    other.construct_outlet(EventReceivePort::new(OUTLET + 1));
    other.destruct_outlet(OUTLET + 1);
    assert_ne!(released.sync_term(), other.sync_term());
}

#[test]
fn each_outlet_of_the_virtual_uart_and_of_the_gpu_gets_no_entry_and_changes_nothing() {
    // Each of these outlets holds another word at +136, so it fails the
    // handler's check of +136; see [`destruct_outlet`].
    const GPU_OPEN: [u64; 2] = [28, 29];
    const GPU_CONTEXT: u64 = 40;
    let mut hv = bound();
    let uart = GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet;
    for change in [
        UartChange::IrqConfigured(VirtualUartIrq {
            outlet: uart,
            bitmap: 0,
        })
        .into(),
        GpuChange::OutletsOpened(GPU_OPEN).into(),
        InterruptChange::OutletConstructed(EventReceivePort::new(GPU_CONTEXT)).into(),
        GpuChange::ContextOutletConstructed {
            slot: 1,
            outlet: GPU_CONTEXT,
        }
        .into(),
    ] {
        hv.apply_change_unchecked(change);
    }
    let before = hv.sync_term();
    for id in [uart, GPU_OPEN[0], GPU_OPEN[1], GPU_CONTEXT] {
        assert_eq!(hv.dispatch(&destruct(id)), no_entry(), "id {id}");
        assert_eq!(hv.refusal(), None, "id {id}");
        assert_eq!(hv.sync_term(), before, "id {id}");
        assert!(hv.event_receive_ports().outlet(id).is_some(), "id {id}");
    }
}

#[test]
fn the_destruct_of_one_of_two_bound_outlets_unbinds_that_outlets_interrupt_id_only() {
    let mut hv = bound();
    assert!(
        matches!(
            hv.dispatch(&request(47)),
            HypercallDisposition::Answered(HypercallAnswer { r3: 0, .. })
        ),
        "{:?}",
        hv.refusal()
    );
    let mut expected = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    expected.push_change(InterruptChange::OutletUnbound(IoIrqBinding {
        interrupt: 47,
        outlet: 31,
    }));
    expected.push_change(InterruptChange::OutletDestructed(31));
    assert_eq!(
        hv.dispatch(&destruct(31)),
        HypercallDisposition::Answered(expected)
    );
    let bindings = hv.groups().interrupt().bindings();
    assert_eq!(bindings.outlet(47), None);
    assert_eq!(bindings.outlet(INTERRUPT), Some(OUTLET));
    assert!(hv.event_receive_ports().outlet(OUTLET).is_some());
    assert!(!hv.event_receive_ports().is_released(OUTLET));
    assert!(hv.event_receive_ports().is_released(31));
}

#[test]
fn destroying_an_outlet_drops_its_pending_event_and_leaves_only_its_released_id() {
    let mut ports = EventReceivePortState::default();
    ports.construct_outlet(EventReceivePort::new(OUTLET));
    ports.set_pending(OUTLET);
    ports.destruct_outlet(OUTLET);
    assert!(!ports.is_pending(OUTLET));
    let mut released_only = EventReceivePortState::default();
    released_only.construct_outlet(EventReceivePort::new(OUTLET));
    released_only.destruct_outlet(OUTLET);
    assert_eq!(ports.sync_term(), released_only.sync_term());
}

#[test]
fn a_connected_outlet_whose_plug_status_doubleword_has_no_storage_is_refused() {
    let mut ports = EventReceivePortState::default();
    ports.construct_outlet(EventReceivePort {
        id: OUTLET,
        connection: Some(KEY),
        plug: 70,
    });
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.register(IrqStateBitmapRegistration {
        key: KEY,
        lpar_address: 0x10_0000,
    });
    let mut bindings = IoIrqBindingState::default();
    bindings.bind(IoIrqBinding {
        interrupt: INTERRUPT,
        outlet: OUTLET,
    });
    let r = destruct(OUTLET);
    assert_eq!(
        destruct_outlet(
            &r,
            Some("4.93"),
            &state(&ports, &bitmaps, &GuestMemory::new(0x1000)),
            &bindings,
            &[]
        ),
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: DESTRUCT_IO_IRQ_OUTLET,
            unit: r.unit,
            pc: r.pc,
            what: unmodelled("an IRQ plug whose status doubleword CellGov holds no storage for"),
        })
    );
}

#[test]
fn a_released_id_above_a_free_captured_id_leaves_the_captured_id_free() {
    let mut ports = boot_ports();
    for outlet in [28, OUTLET] {
        ports.construct_outlet(EventReceivePort::new(outlet));
    }
    ports.destruct_outlet(OUTLET);
    let spes = boot_spes();
    assert_eq!(table(&ports, &spes).check_captured("4.93", 29), Ok(()));
}

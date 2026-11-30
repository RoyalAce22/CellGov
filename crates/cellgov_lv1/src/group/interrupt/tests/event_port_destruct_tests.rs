//! Hypercall 19, and the released id that it leaves.

use std::sync::OnceLock;

use super::*;
use crate::group::device_bus::{DeviceBusChange, StorageDevicePort};
use crate::group::interrupt::bitmap::{
    IrqStateBitmapRegistration, IrqStateBitmapState, StatusShadowWrite,
};
use crate::group::memory::address_space::AddressSpaceState;
use crate::group::network::NetworkChange;
use crate::group::spe::{LogicalSpe, LogicalSpeState, SpeChange, TransitionNotifier};
use crate::group::uart::{UartChange, VirtualUartIrq};
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::event_port::game_os_port_calls;
use cellgov_ps3_abi::lv1::spe::GAME_OS_SPE_CALLS;
use cellgov_ps3_abi::lv1::uart::GAME_OS_VIRTUAL_UART_IRQ_CALLS;
use cellgov_time::GuestTicks;

/// The `sc` of 19 in the kernel's port teardown
/// [OFW-4.93 lv2_kernel a:0x80000000000963D4].
const TEARDOWN_SC: u64 = 0x8000_0000_0009_63D4;

/// Thread 0 of the logical PPE 1.
const KEY: IrqStateBitmapKey = IrqStateBitmapKey {
    ppe_id: 1,
    thread: 0,
};

fn destruct(id: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[0] = id;
    HypercallRequest {
        unit: UnitId::new(1),
        number: DESTRUCT_EVENT_RECEIVE_PORT,
        inputs,
        pc: TEARDOWN_SC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
    }
}

fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: DESTRUCT_EVENT_RECEIVE_PORT,
        unit: r.unit,
        pc: r.pc,
        what,
    })
}

fn no_entry() -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(
        EVENT_PORT_DESTRUCT_NO_ENTRY_R3,
        [],
    ))
}

fn destroyed(id: u64) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(InterruptChange::PortDestructed(id));
    HypercallDisposition::Answered(answer)
}

/// The boot SPE of the 4.93 kernel.
fn boot_spe() -> LogicalSpe {
    LogicalSpe {
        id: GAME_OS_SPE_CALLS[0].calls[0].id,
        spe_type: 1,
        vas_id: 2,
        area: 0x0000_4c00_0028_0000,
        shadow: 0x0000_3000_0000_6000,
        shadow_real: 0x1100_0000,
    }
}

/// The 4.93 hypervisor that holds the kernel's boot address space, its
/// ports, the boot SPE and that SPE's irq outlets.
fn booted() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.hold_boot_address_space();
    hv.set_firmware("4.93");
    for call in game_os_port_calls("4.93").expect("the 4.93 port calls") {
        hv.apply_change_unchecked(
            InterruptChange::PortConstructed(EventReceivePort::new(call.id)).into(),
        );
    }
    for id in GAME_OS_SPE_CALLS[0].calls[0].outlets {
        hv.apply_change_unchecked(
            InterruptChange::OutletConstructed(EventReceivePort::new(id)).into(),
        );
    }
    hv.apply_change_unchecked(SpeChange::Constructed(boot_spe()).into());
    hv
}

fn first_port(hv: &Hypervisor) -> u64 {
    *hv.event_receive_ports()
        .ports()
        .keys()
        .next()
        .expect("a boot port")
}

#[test]
fn the_hypervisor_destroys_the_port_and_keeps_its_id_released() {
    let mut hv = booted();
    let port = first_port(&hv);
    let before = hv.sync_term();
    assert_eq!(hv.dispatch(&destruct(port)), destroyed(port));
    assert_eq!(hv.refusal(), None);
    assert_eq!(hv.event_receive_ports().port(port), None);
    assert!(hv.event_receive_ports().is_released(port));
    assert_ne!(hv.sync_term(), before);
}

#[test]
fn a_destroyed_port_loses_its_pending_event() {
    let mut hv = booted();
    let port = first_port(&hv);
    hv.apply_change_unchecked(InterruptChange::EventPending(port).into());
    assert!(hv.event_receive_ports().is_pending(port));
    assert_eq!(hv.dispatch(&destruct(port)), destroyed(port));
    assert!(!hv.event_receive_ports().is_pending(port));
}

#[test]
fn a_released_id_gets_no_entry_with_r3_marked_and_changes_nothing() {
    let mut hv = booted();
    let port = first_port(&hv);
    assert_eq!(hv.dispatch(&destruct(port)), destroyed(port));
    let before = hv.sync_term();
    assert_eq!(hv.dispatch(&destruct(port)), no_entry());
    assert_eq!(hv.sync_term(), before);
}

/// An irq outlet fails the check of +136, and the logical PPE, a logical
/// SPE and an address space fail the class check; see
/// [`cellgov_ps3_abi::lv1::event_port`].
#[test]
fn an_outlet_the_logical_ppe_a_logical_spe_and_an_address_space_get_no_entry() {
    let mut hv = booted();
    let uart = GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet;
    hv.apply_change_unchecked(
        UartChange::IrqConfigured(VirtualUartIrq {
            outlet: uart,
            bitmap: 0,
        })
        .into(),
    );
    let ppe = game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id");
    let outlets = GAME_OS_SPE_CALLS[0].calls[0].outlets;
    assert_eq!(outlets.len(), 3);
    let before = hv.sync_term();
    for id in outlets.into_iter().chain([uart, ppe, boot_spe().id, 2]) {
        assert_eq!(hv.dispatch(&destruct(id)), no_entry(), "id {id}");
    }
    assert_eq!(hv.sync_term(), before);
    assert_eq!(hv.refusal(), None);
}

#[test]
fn an_id_that_names_no_object_is_refused() {
    let mut hv = booted();
    let id = *hv
        .event_receive_ports()
        .ports()
        .keys()
        .last()
        .expect("a port")
        + 100;
    let r = destruct(id);
    assert_eq!(
        hv.dispatch(&r),
        refused(
            &r,
            "an event receive port destruct whose port id names no object CellGov holds"
        )
    );
}

#[test]
fn a_port_that_197_connected_is_refused_for_each_device() {
    let changes = |port: u64| -> [crate::group::state::StateChange; 3] {
        [
            NetworkChange::InterruptPortConnected(port).into(),
            DeviceBusChange::StorageBusPortConnected(port).into(),
            DeviceBusChange::StorageDevicePortConnected(StorageDevicePort { device: 3, port })
                .into(),
        ]
    };
    for index in 0..3 {
        let mut hv = booted();
        let port = first_port(&hv);
        hv.apply_change_unchecked(changes(port)[index].clone());
        let r = destruct(port);
        assert_eq!(
            hv.dispatch(&r),
            refused(
                &r,
                "an event receive port destruct of a port that connect_interrupt_event_receive_port connected, which lv1 leaves connected"
            ),
            "change {index}"
        );
        assert!(hv.event_receive_ports().port(port).is_some());
    }
}

#[test]
fn a_transition_notifiers_port_is_refused() {
    let mut hv = booted();
    let port = first_port(&hv);
    hv.apply_change_unchecked(
        SpeChange::NotifierSet(TransitionNotifier {
            spe: boot_spe().id,
            port,
            mask: 1,
        })
        .into(),
    );
    let r = destruct(port);
    assert_eq!(
        hv.dispatch(&r),
        refused(
            &r,
            "an event receive port destruct of a transition notifier's port, whose link to the port lv1's image read does not show"
        )
    );
}

/// The destruct state of `ports`, `bitmaps` and `storage`, with no other
/// object, no notifier and no 197 connection.
fn state<'a>(
    ports: &'a EventReceivePortState,
    bitmaps: &'a IrqStateBitmapState,
    storage: &'a GuestMemory,
) -> DestructState<'a> {
    static SPACES: OnceLock<AddressSpaceState> = OnceLock::new();
    static SPES: OnceLock<LogicalSpeState> = OnceLock::new();
    static NOTIFIERS: OnceLock<TransitionNotifierState> = OnceLock::new();
    static NETWORK: OnceLock<NetworkState> = OnceLock::new();
    static DEVICES: OnceLock<DeviceBusState> = OnceLock::new();
    DestructState {
        plug: PlugState {
            spaces: SPACES.get_or_init(AddressSpaceState::default),
            spes: SPES.get_or_init(LogicalSpeState::default),
            bitmaps,
            ports,
            storage,
        },
        notifiers: NOTIFIERS.get_or_init(TransitionNotifierState::default),
        network: NETWORK.get_or_init(NetworkState::default),
        devices: DEVICES.get_or_init(DeviceBusState::default),
        uart_outlet: None,
    }
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let mut ports = EventReceivePortState::default();
    ports.construct(EventReceivePort::new(7));
    let bitmaps = IrqStateBitmapState::default();
    let storage = GuestMemory::new(0x1000);
    let r = destruct(7);
    for firmware in [None, Some("4.92"), Some("3.55")] {
        assert_eq!(
            destruct_port(&r, firmware, &state(&ports, &bitmaps, &storage)),
            refused(
                &r,
                "an event receive port destruct at a firmware whose lv1 handler is not read"
            ),
            "{firmware:?}"
        );
    }
}

/// lv1 clears the plug's bit through the function
/// [OFW-4.93 lv1 a:0x2C3794] before it clears the object table's slot
/// [OFW-4.93 lv1 a:0x2DFF94-0x2E00DC].
#[test]
fn a_plug_connected_port_has_its_plug_bit_cleared_before_the_destroy() {
    let mut ports = EventReceivePortState::default();
    ports.construct(EventReceivePort {
        id: 7,
        connection: Some(KEY),
        plug: 70,
    });
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.write_shadow(StatusShadowWrite {
        key: KEY,
        index: 1,
        value: 0x8200_0000_0000_0000,
    });
    let storage = GuestMemory::new(0x1000);
    let mut expected = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    expected.push_change(InterruptChange::StatusShadow(StatusShadowWrite {
        key: KEY,
        index: 1,
        value: 0x8000_0000_0000_0000,
    }));
    expected.push_change(InterruptChange::PortDestructed(7));
    assert_eq!(
        destruct_port(
            &destruct(7),
            Some("4.93"),
            &state(&ports, &bitmaps, &storage)
        ),
        HypercallDisposition::Answered(expected)
    );
}

#[test]
fn a_plug_connected_port_whose_status_doubleword_has_no_storage_is_refused() {
    let mut ports = EventReceivePortState::default();
    ports.construct(EventReceivePort {
        id: 7,
        connection: Some(KEY),
        plug: 70,
    });
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.register(IrqStateBitmapRegistration {
        key: KEY,
        lpar_address: 0x1000,
    });
    let storage = GuestMemory::new(0x1000);
    let r = destruct(7);
    assert_eq!(
        destruct_port(&r, Some("4.93"), &state(&ports, &bitmaps, &storage)),
        refused(
            &r,
            "an IRQ plug whose status doubleword CellGov holds no storage for"
        )
    );
}

#[test]
fn a_destroyed_ports_id_is_released_and_no_longer_held() {
    let mut ports = EventReceivePortState::default();
    ports.construct(EventReceivePort::new(7));
    ports.destruct_port(7);
    let spes = LogicalSpeState::default();
    let spaces = AddressSpaceState::default();
    let table = ObjectTable {
        ports: &ports,
        spes: &spes,
        spaces: &spaces,
    };
    assert!(!table.holds(7));
    assert!(ports.is_released(7));
    assert_eq!(ports.ports().len(), 0);
}

#[test]
fn a_released_port_id_adds_a_hash_term_that_its_port_did_not() {
    let mut released = EventReceivePortState::default();
    released.construct(EventReceivePort::new(7));
    let held = released.sync_term();
    released.destruct_port(7);
    assert_ne!(released.sync_term(), held);
    assert_ne!(
        released.sync_term(),
        EventReceivePortState::default().sync_term()
    );
}

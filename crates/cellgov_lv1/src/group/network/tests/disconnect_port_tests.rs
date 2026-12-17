use super::*;
use crate::answer::HypercallRefusal;
use crate::group::device_bus::{StorageBusOpen, StorageDeviceOpen, StorageDevicePort};
use crate::{answered_numbers, Hypervisor};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{
    CONNECT_INTERRUPT_EVENT_RECEIVE_PORT, CONSTRUCT_EVENT_RECEIVE_PORT, OPEN_DEVICE,
};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's call in its interrupt teardown
/// [OFW-4.93 lv2_kernel a:0x80000000000963C8].
const KERNEL_SC: u64 = 0x8000_0000_0009_63C8;

/// The `sc` of the kernel's `construct_event_receive_port` that makes the
/// network device's port [OFW-4.93 lv2_kernel a:0x80000000000A28E0].
const KERNEL_PORT_SC: u64 = 0x8000_0000_000A_28E0;

/// The port id that the console capture `tests/micro/lv1/lv1_network_port_id`
/// reads for the network device's port.
const NETWORK_PORT: u64 = 19;

/// The port id that the console capture `lv1_storage_device_port_ids`
/// reads in the game OS slot of storage device 0.
const DEVICE_0_PORT: u64 = 21;

/// An id that names no port that lv1 connected.
const OTHER: u64 = 22;

/// The call for device `device` of bus `bus`, with the port `port` and
/// the interrupt id `interrupt`.
fn request(bus: u64, device: u64, port: u64, interrupt: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..4].copy_from_slice(&[bus, device, port, interrupt]);
    HypercallRequest {
        unit: UnitId::new(0),
        number: DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(40_000),
        time_base: 0,
    }
}

/// The hypervisor's state at the call.
#[derive(Default)]
struct Held {
    devices: DeviceBusState,
    network: NetworkState,
}

impl Held {
    /// The network device open with its port connected, the storage bus
    /// and storage device 0 open, and no storage port connected.
    fn opened() -> Self {
        let mut held = Self::default();
        held.devices.apply(DeviceBusChange::Opened(NETWORK_DEVICE));
        held.devices
            .apply(DeviceBusChange::StorageBusOpened(StorageBusOpen { r5: 0 }));
        held.devices
            .apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
                device: 0,
                r5: 0x8000_0000_0000_0000,
            }));
        held.network
            .apply(NetworkChange::InterruptPortConnected(NETWORK_PORT));
        held
    }

    /// [`Held::opened`] with the storage bus port `bus_port` and the port
    /// of storage device 0 connected.
    fn connected(bus_port: u64) -> Self {
        let mut held = Self::opened();
        held.devices
            .apply(DeviceBusChange::StorageBusPortConnected(bus_port));
        held.devices
            .apply(DeviceBusChange::StorageDevicePortConnected(
                StorageDevicePort {
                    device: 0,
                    port: DEVICE_0_PORT,
                },
            ));
        held
    }

    fn disconnect(&self, r: &HypercallRequest) -> HypercallDisposition {
        self.disconnect_at(r, Some("4.93"))
    }

    fn disconnect_at(&self, r: &HypercallRequest, firmware: Option<&str>) -> HypercallDisposition {
        disconnect_port(r, firmware, &self.devices, &self.network)
    }
}

fn answered(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7]))
}

fn disconnected_by(change: impl Into<StateChange>) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    answer.push_change(change);
    HypercallDisposition::Answered(answer)
}

fn refused(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

fn r3_of(disposition: &HypercallDisposition) -> Option<u64> {
    match disposition {
        HypercallDisposition::Answered(answer) => Some(answer.r3),
        HypercallDisposition::Refused(_) => None,
    }
}

/// [OFW-4.93 lv1 a:0x245E98-0x245EA0] unlinks the connected port, and
/// [OFW-4.93 lv1 a:0x2368EC] returns its 0 zero-extended.
#[test]
fn a_call_for_the_network_device_and_its_port_gets_0_and_disconnects_it() {
    let held = Held::opened();
    assert_eq!(
        held.disconnect(&request(1, 0, NETWORK_PORT, 0)),
        disconnected_by(NetworkChange::InterruptPortDisconnected)
    );
    let mut network = held.network.clone();
    network.apply(NetworkChange::InterruptPortDisconnected);
    assert_eq!(network.interrupt_port(), None);
}

/// [OFW-4.93 lv1 a:0x2559F4-0x255A04] unlinks the slot's port, and
/// [OFW-4.93 lv1 a:0x255AC0] returns 0.
#[test]
fn a_call_for_a_storage_object_and_its_port_gets_0_and_disconnects_it() {
    let held = Held::connected(20);
    assert_eq!(
        held.disconnect(&request(4, u64::MAX, 20, 0)),
        disconnected_by(DeviceBusChange::StorageBusPortDisconnected)
    );
    assert_eq!(
        held.disconnect(&request(4, 0, DEVICE_0_PORT, 0)),
        disconnected_by(DeviceBusChange::StorageDevicePortDisconnected(0))
    );
    let mut devices = held.devices.clone();
    devices.apply(DeviceBusChange::StorageBusPortDisconnected);
    devices.apply(DeviceBusChange::StorageDevicePortDisconnected(0));
    assert_eq!(devices.storage_bus_port(), None);
    assert_eq!(devices.storage_device_port(0), None);
    assert!(devices.storage_bus_open().is_some());
    assert!(devices.storage_device_open(0).is_some());
}

/// The device object is the one that r4 names, at +3816 + 8 x id of the
/// storage bus object [OFW-4.93 lv1 a:0x2366E0-0x2366F8], so a device other
/// than 0 takes its own open and its own port.
#[test]
fn a_storage_device_other_than_0_takes_its_own_open_and_port() {
    const DEVICE_1_PORT: u64 = 23;
    let mut held = Held::connected(20);
    held.devices
        .apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
            device: 1,
            r5: 0x8000_0000_0000_0000,
        }));
    held.devices
        .apply(DeviceBusChange::StorageDevicePortConnected(
            StorageDevicePort {
                device: 1,
                port: DEVICE_1_PORT,
            },
        ));
    assert_eq!(
        held.disconnect(&request(4, 1, DEVICE_1_PORT, 0)),
        disconnected_by(DeviceBusChange::StorageDevicePortDisconnected(1))
    );
    assert_eq!(
        held.disconnect(&request(4, 1, DEVICE_0_PORT, 0)),
        answered(DISCONNECT_PORT_NO_PORT_R3)
    );
    assert_eq!(
        held.disconnect(&request(4, 2, DEVICE_1_PORT, 0)),
        answered(STORAGE_PORT_NOT_OPEN_R3)
    );
    let mut devices = held.devices.clone();
    devices.apply(DeviceBusChange::StorageDevicePortDisconnected(1));
    assert_eq!(devices.storage_device_port(1), None);
    assert_eq!(
        devices.storage_device_port(0).map(|slot| slot.port),
        Some(DEVICE_0_PORT)
    );
}

/// [OFW-4.93 lv1 a:0x245E74-0x245E94] and
/// [OFW-4.93 lv1 a:0x2559C4-0x2559F0] give -6 for a port other than the
/// connected one, and for no connected port;
/// [OFW-4.93 lv1 a:0x2368F4-0x236900] and
/// [OFW-4.93 lv1 a:0x236820-0x23684C] mark r5.
#[test]
fn an_id_other_than_the_connected_port_gets_r5_marked() {
    let connected = Held::connected(20);
    let opened = Held::opened();
    let cases = [
        (&connected, request(1, 0, OTHER, 0)),
        (&connected, request(1, 0, (1 << 32) | NETWORK_PORT, 0)),
        (&connected, request(4, u64::MAX, DEVICE_0_PORT, 0)),
        (&connected, request(4, 0, 20, 0)),
        (&opened, request(4, u64::MAX, 20, 0)),
        (&opened, request(4, 0, DEVICE_0_PORT, 0)),
    ];
    assert_eq!(cases.len(), 6);
    for (held, call) in cases {
        assert_eq!(
            held.disconnect(&call),
            answered(DISCONNECT_PORT_NO_PORT_R3),
            "{call:?}"
        );
    }
    let mut none = Held::opened();
    none.network.apply(NetworkChange::InterruptPortDisconnected);
    assert_eq!(
        none.disconnect(&request(1, 0, NETWORK_PORT, 0)),
        answered(DISCONNECT_PORT_NO_PORT_R3)
    );
}

/// [OFW-4.93 lv1 a:0x236750-0x236754] and
/// [OFW-4.93 lv1 a:0x2366D8-0x2366DC] check all 64 bits of r6 before the
/// port.
#[test]
fn an_r6_other_than_0_gets_r6_marked_before_the_port_check() {
    let held = Held::connected(20);
    for interrupt in [1, 1 << 32, u64::MAX] {
        for call in [
            request(1, 0, OTHER, interrupt),
            request(4, u64::MAX, OTHER, interrupt),
            request(4, 0, OTHER, interrupt),
        ] {
            assert_eq!(
                held.disconnect(&call),
                answered(DISCONNECT_PORT_INTERRUPT_R3),
                "{call:?}"
            );
        }
    }
}

/// The access check [OFW-4.93 lv1 a:0x2366A4-0x2366AC] runs before the
/// r6 check, so a device that the partition did not open gets -11.
#[test]
fn a_call_for_a_device_the_partition_did_not_open_gets_wrong_state_before_r6() {
    let held = Held::default();
    let cases = [
        (request(1, 0, NETWORK_PORT, 1), INTERRUPT_PORT_NOT_OPEN_R3),
        (request(4, u64::MAX, OTHER, 1), STORAGE_PORT_NOT_OPEN_R3),
        (request(4, 0, DEVICE_0_PORT, 1), STORAGE_PORT_NOT_OPEN_R3),
    ];
    assert_eq!(cases.len(), 3);
    for (call, r3) in cases {
        assert_eq!(held.disconnect(&call), answered(r3), "{call:?}");
    }
}

/// The access check calls the method of the object that r4 names
/// [OFW-4.93 lv1 a:0x2364E8-0x236530]. So the open of the storage bus does
/// not pass the check for a storage device, and the open of a storage
/// device does not pass the check for the storage bus.
#[test]
fn the_open_of_one_storage_object_does_not_pass_the_check_of_another() {
    let mut bus_only = Held::default();
    bus_only
        .devices
        .apply(DeviceBusChange::StorageBusOpened(StorageBusOpen { r5: 0 }));
    bus_only
        .devices
        .apply(DeviceBusChange::StorageBusPortConnected(20));
    assert_eq!(
        bus_only.disconnect(&request(4, 0, DEVICE_0_PORT, 0)),
        answered(STORAGE_PORT_NOT_OPEN_R3)
    );
    let mut device_only = Held::default();
    device_only
        .devices
        .apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
            device: 0,
            r5: 0x8000_0000_0000_0000,
        }));
    device_only
        .devices
        .apply(DeviceBusChange::StorageDevicePortConnected(
            StorageDevicePort {
                device: 0,
                port: DEVICE_0_PORT,
            },
        ));
    assert_eq!(
        device_only.disconnect(&request(4, u64::MAX, DEVICE_0_PORT, 0)),
        answered(STORAGE_PORT_NOT_OPEN_R3)
    );
}

/// [OFW-4.93 lv1 a:0x305C24-0x305C28] checks the range over all 64 bits
/// before the access check refuses bus 0 or a device of bus 4 above 6.
#[test]
fn each_failed_bus_or_device_check_gets_its_marked_status() {
    let held = Held::default();
    let cases = [
        (request(5, 0, OTHER, 1), DISCONNECT_PORT_BUS_RANGE_R3),
        (
            request((1 << 32) | 1, 0, OTHER, 1),
            DISCONNECT_PORT_BUS_RANGE_R3,
        ),
        (request(0, 0, OTHER, 1), INTERRUPT_PORT_NO_BUS_R3),
        (request(4, 7, OTHER, 1), STORAGE_PORT_NO_DEVICE_R3),
        (
            request(4, u64::MAX - 1, OTHER, 1),
            STORAGE_PORT_NO_DEVICE_R3,
        ),
    ];
    assert_eq!(cases.len(), 5);
    for (call, r3) in cases {
        assert_eq!(held.disconnect(&call), answered(r3), "{call:?}");
    }
}

#[test]
fn a_call_for_an_unread_bus_or_device_is_a_refusal() {
    let held = Held::connected(20);
    let cases = [
        (request(2, 0, OTHER, 0), OTHER_BUS.what),
        (request(3, 0, OTHER, 0), OTHER_BUS.what),
        (request(1, 1, NETWORK_PORT, 0), OTHER_DEVICE.what),
        (request(4, 6, OTHER, 0), STORAGE_DEVICE.what),
    ];
    assert_eq!(cases.len(), 4);
    for (call, what) in cases {
        assert_eq!(held.disconnect(&call), refused(&call, what), "{call:?}");
    }
}

#[test]
fn a_call_at_a_firmware_whose_handler_is_not_read_is_a_refusal() {
    let call = request(1, 0, NETWORK_PORT, 0);
    for firmware in [None, Some("3.70"), Some("4.92")] {
        assert_eq!(
            Held::opened().disconnect_at(&call, firmware),
            refused(&call, UNREAD_FIRMWARE.what),
            "{firmware:?}"
        );
    }
}

#[test]
fn the_hypervisor_answers_198_and_a_later_197_connects_the_port_again() {
    assert!(answered_numbers().contains(&DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT));
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.hold_boot_objects_below(
        cellgov_ps3_abi::lv1::event_port::game_os_port_id("4.93", 0, KERNEL_PORT_SC)
            .expect("the captured id of the port call"),
    );
    let call = |number: u64, pc: u64, inputs: [u64; 4]| HypercallRequest {
        number,
        pc,
        ..request(inputs[0], inputs[1], inputs[2], inputs[3])
    };
    let open = call(OPEN_DEVICE, KERNEL_SC, [1, 0, 0, 0]);
    assert_eq!(r3_of(&hv.dispatch(&open)), Some(0));
    let port = match hv.dispatch(&call(CONSTRUCT_EVENT_RECEIVE_PORT, KERNEL_PORT_SC, [0; 4])) {
        HypercallDisposition::Answered(made) => made.outputs().expect("a table return")[0],
        HypercallDisposition::Refused(refusal) => panic!("{refusal:?}"),
    };
    let connect = call(
        CONNECT_INTERRUPT_EVENT_RECEIVE_PORT,
        KERNEL_SC,
        [1, 0, port, 0],
    );
    let before = hv.sync_term();
    assert_eq!(r3_of(&hv.dispatch(&connect)), Some(0));
    assert_ne!(hv.sync_term(), before);
    assert_eq!(r3_of(&hv.dispatch(&request(1, 0, port, 0))), Some(0));
    assert_eq!(hv.groups().network().interrupt_port(), None);
    assert_eq!(hv.sync_term(), before);
    assert_eq!(
        r3_of(&hv.dispatch(&request(1, 0, port, 0))),
        Some(DISCONNECT_PORT_NO_PORT_R3)
    );
    assert_eq!(r3_of(&hv.dispatch(&connect)), Some(0));
    assert_eq!(hv.groups().network().interrupt_port(), Some(port));
}

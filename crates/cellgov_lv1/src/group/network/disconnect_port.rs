//! Hypercall 198, `disconnect_interrupt_event_receive_port`: lv1
//! disconnects the event receive port that hypercall 197 connected.
//!
//! The network state holds the network device's port, and the device bus
//! state holds the port of the storage bus and of each storage device.
//! lv1 gives -6 for each id other than the connected port. The handler
//! compares r5 with that port alone.
//!
//! Facts: `hcall:disconnect_interrupt_event_receive_port`, `topic:lv1.network.state_word`,
//! `topic:lv1.network.access_check`, `topic:lv1.network.port_disconnect_function`,
//! `topic:lv1.network.storage_disconnect`,
//! `topic:lv1.network.4_93_kernel_s_call_of_disconnect_interrupt_event_receive_port`.

use cellgov_ps3_abi::lv1::call::DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT;
use cellgov_ps3_abi::lv1::device_bus::{STORAGE_BUS, STORAGE_BUS_DEVICE};
use cellgov_ps3_abi::lv1::network::{
    disconnect_port_handler, storage_device_port_read, DISCONNECT_PORT_BUS_RANGE_R3,
    DISCONNECT_PORT_INTERRUPT_R3, DISCONNECT_PORT_NO_PORT_R3, INTERRUPT_PORT_NOT_OPEN_R3,
    INTERRUPT_PORT_NO_BUS_R3, STATUS_INDICATOR_BUS, STATUS_INDICATOR_BUS_MAX,
    STATUS_INDICATOR_DEVICE, STORAGE_PORT_NOT_OPEN_R3, STORAGE_PORT_NO_DEVICE_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::storage::STORAGE_DEVICE_ID_MAX;

use super::indicator::NETWORK_DEVICE;
use super::interrupt_port::lv1_answer;
use super::{NetworkChange, NetworkState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::{DeviceBusChange, DeviceBusState};
use crate::group::hypercall::Hypercall;
use crate::group::state::StateChange;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT,
    name: "disconnect_interrupt_event_receive_port",
    cost: None,
    handler: |request, input| {
        disconnect_port(
            request,
            input.firmware,
            input.groups.device_bus(),
            input.groups.network(),
        )
    },
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError = UnmodelledError::new(
    "a disconnect_interrupt_event_receive_port at a firmware whose lv1 handler is not read",
);

/// The call for bus 2 or 3.
const OTHER_BUS: UnmodelledError = UnmodelledError::new(
    "a disconnect_interrupt_event_receive_port for bus 2 or 3, whose lv1 path is not read",
);

/// The call for a device of bus 1 other than the network device.
const OTHER_DEVICE: UnmodelledError = UnmodelledError::new(
    "a disconnect_interrupt_event_receive_port for a device of bus 1 other than the network \
     device, whose lv1 path is not read",
);

/// The call for a device of bus 4 from 0 to 6 that the firmware's storage
/// bus table holds no entry for.
///
/// lv1's access check calls a method of the device's object
/// [OFW-4.93 lv1 a:0x2364F8-0x236530], and no source gives that object.
const STORAGE_DEVICE: UnmodelledError = UnmodelledError::new(
    "a disconnect_interrupt_event_receive_port for a device of bus 4 from 0 to 6 that the \
     firmware's storage bus table holds no entry for, whose device object CellGov does not model",
);

/// 0 with r4 to r10 cleared, and `change`.
fn disconnected(change: impl Into<StateChange>) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(change);
    HypercallDisposition::Answered(answer)
}

/// Hypercall 198: disconnects the port r5 from the interrupt of device r4
/// of bus r3.
///
/// The answer clears r4 to r10. A call that fails one of lv1's checks
/// gets lv1's own r3, in lv1's order:
/// 1. a bus id above 4 gets [`DISCONNECT_PORT_BUS_RANGE_R3`];
/// 2. the access check of hypercall 197;
/// 3. an r6 other than 0 gets [`DISCONNECT_PORT_INTERRUPT_R3`];
/// 4. an id other than the connected port gets
///    [`DISCONNECT_PORT_NO_PORT_R3`].
///
/// A call that passes them gets 0, and the answer removes the port.
///
/// The model makes these assumptions:
/// - An open network device has the state word 2.
/// - The connected port has the byte 1 at +148 and holds a reference.
///   Its constructor succeeded, and no answered call drops them.
/// - The partition's slot of a storage object is the slot that its open
///   took.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 is bus 2 or 3;
/// - r4 names a device of bus 1 other than the network device;
/// - r4 names a device of bus 4 from 0 to 6 that the firmware's storage
///   bus table holds no entry for.
pub(crate) fn disconnect_port(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
    network: &NetworkState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| disconnect_port_handler(fw).is_some()) else {
        return UNREAD_FIRMWARE.refusal(request);
    };
    let (bus, device, port, interrupt) = (request.r(3), request.r(4), request.r(5), request.r(6));
    if bus > STATUS_INDICATOR_BUS_MAX {
        return lv1_answer(DISCONNECT_PORT_BUS_RANGE_R3);
    }
    if bus == 0 {
        return lv1_answer(INTERRUPT_PORT_NO_BUS_R3);
    }
    if bus == STORAGE_BUS {
        return disconnect_storage_port(request, firmware, devices);
    }
    if bus != STATUS_INDICATOR_BUS {
        return OTHER_BUS.refusal(request);
    }
    if device != STATUS_INDICATOR_DEVICE {
        return OTHER_DEVICE.refusal(request);
    }
    if !devices.is_open(NETWORK_DEVICE) {
        return lv1_answer(INTERRUPT_PORT_NOT_OPEN_R3);
    }
    if interrupt != 0 {
        return lv1_answer(DISCONNECT_PORT_INTERRUPT_R3);
    }
    if network.interrupt_port() != Some(port) {
        return lv1_answer(DISCONNECT_PORT_NO_PORT_R3);
    }
    disconnected(NetworkChange::InterruptPortDisconnected)
}

/// Hypercall 198 for bus 4: disconnects the port r5 from the partition's
/// slot of the storage bus or of a storage device.
///
/// The answers and their order are those of [`disconnect_port`], with the
/// access check of the storage bus: a device id above 6, other than -1,
/// gets [`STORAGE_PORT_NO_DEVICE_R3`], and a partition that did not open
/// the device gets [`STORAGE_PORT_NOT_OPEN_R3`].
fn disconnect_storage_port(
    request: &HypercallRequest,
    firmware: &str,
    devices: &DeviceBusState,
) -> HypercallDisposition {
    let (device, port, interrupt) = (request.r(4), request.r(5), request.r(6));
    let (open, connected, change) = if device <= STORAGE_DEVICE_ID_MAX {
        if !storage_device_port_read(firmware, device) {
            return STORAGE_DEVICE.refusal(request);
        }
        (
            devices.storage_device_open(device).is_some(),
            devices.storage_device_port(device).map(|slot| slot.port),
            DeviceBusChange::StorageDevicePortDisconnected(device),
        )
    } else if device == STORAGE_BUS_DEVICE {
        (
            devices.storage_bus_open().is_some(),
            devices.storage_bus_port(),
            DeviceBusChange::StorageBusPortDisconnected,
        )
    } else {
        return lv1_answer(STORAGE_PORT_NO_DEVICE_R3);
    };
    if !open {
        return lv1_answer(STORAGE_PORT_NOT_OPEN_R3);
    }
    if interrupt != 0 {
        return lv1_answer(DISCONNECT_PORT_INTERRUPT_R3);
    }
    if connected != Some(port) {
        return lv1_answer(DISCONNECT_PORT_NO_PORT_R3);
    }
    disconnected(change)
}

#[cfg(test)]
#[path = "tests/disconnect_port_tests.rs"]
mod tests;

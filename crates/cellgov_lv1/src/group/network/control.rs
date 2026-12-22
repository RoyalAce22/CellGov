//! This module answers `net_control` requests in [`cellgov_ps3_abi::lv1::network`]. Request 1 uses the hypervisor's console identity for the MAC address. Request 4 looks up the VLAN ID for a selector.
//!
//! Facts: `topic:lv1.network.request_1_the_mac_address`, `topic:lv1.network.request_4_the_vlan_id`.

use cellgov_ps3_abi::lv1::call::NET_CONTROL;
use cellgov_ps3_abi::lv1::network::{
    net_control_device_r3, net_control_handler, net_control_request_range_r3, net_control_vlan_id,
    VlanAnswer, VlanFields, CONSOLE_VLAN_FIELDS, NET_CONTROL_GET_MAC_ADDRESS,
    NET_CONTROL_GET_VLAN_ID, NET_CONTROL_WRONG_STATE_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::state_word::{state_word, StateWord};
use super::NetworkState;
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::identity::ConsoleIdentity;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: NET_CONTROL,
    name: "net_control",
    cost: None,
    handler: |request, input| {
        net_control(
            request,
            input.firmware,
            input.groups.device_bus(),
            input.groups.network(),
            input.identity,
            CONSOLE_VLAN_FIELDS,
        )
    },
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a net_control at a firmware whose lv1 handler is not read");

/// The call before the partition ever opened the network device.
const DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_control before the partition opened the network device, whose state word lv1's init \
     sets",
);

/// The call for a request code that only the privilege bit passes.
const PRIVILEGED_REQUEST: UnmodelledError = UnmodelledError::new(
    "a net_control request above 11, whose check reads a privilege bit that no lv1 reading gives \
     for the partition",
);

/// The call for a request code from 2 to 11 other than 4.
const UNMODELLED_REQUEST: UnmodelledError = UnmodelledError::new(
    "a net_control request from 2 to 11 other than 4, whose answer CellGov does not model",
);

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 194 sends request r5 with inputs r6 to r8 to device r4 on bus r3.
///
/// On success, r4 carries either the MAC address from `identity` or the VLAN ID from [`net_control_vlan_id`]. A torn-down device gets [`NET_CONTROL_WRONG_STATE_R3`].
///
/// The model makes these assumptions:
/// - The device's flag byte at +0 is not 0.
/// - lv1's global object holds `vlan_fields` at +28 and +32.
/// - The doubleword that request 1 reads is the device's MAC address.
///
/// The console capture shows the first two, and no image read shows a store to them.
///
/// The model refuses requests that require the privilege bit. It also refuses request codes 2 through 11 except 4.
///
/// The model also refuses unknown firmware or a device that the partition has never opened.
///
/// Facts: `hcall:net_control`, `topic:lv1.network.request_function`,
/// `topic:lv1.network.state_word`, `topic:lv1.network.teardown_and_the_reopen`.
pub(crate) fn net_control(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
    network: &NetworkState,
    identity: &ConsoleIdentity,
    vlan_fields: VlanFields,
) -> HypercallDisposition {
    if firmware.and_then(net_control_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    if let Some(r3) = net_control_device_r3(request.r(3), request.r(4)) {
        return lv1_answer(r3);
    }
    match state_word(devices, network) {
        StateWord::Set => {}
        StateWord::TornDown => return lv1_answer(NET_CONTROL_WRONG_STATE_R3),
        StateWord::Unread => return DEVICE_NOT_OPEN.refusal(request),
    }
    let code = request.r(5);
    if let Some(r3) = net_control_request_range_r3(code, true) {
        return lv1_answer(r3);
    }
    if net_control_request_range_r3(code, false).is_some() {
        return PRIVILEGED_REQUEST.refusal(request);
    }
    match code {
        NET_CONTROL_GET_MAC_ADDRESS => success(identity.mac_address),
        NET_CONTROL_GET_VLAN_ID => match net_control_vlan_id(request.r(6), vlan_fields) {
            VlanAnswer::Id(id) => success(id),
            VlanAnswer::Failed(r3) => lv1_answer(r3),
        },
        _ => UNMODELLED_REQUEST.refusal(request),
    }
}

/// r3 = 0 with `r4` in r4 and r5 to r10 cleared.
fn success(r4: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(
        zero_extended(LV1_SUCCESS),
        [r4, 0],
    ))
}

#[cfg(test)]
#[path = "tests/control_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/control_vlan_tests.rs"]
mod vlan_tests;

#[cfg(test)]
#[path = "tests/control_vlan_fields_tests.rs"]
mod vlan_fields_tests;

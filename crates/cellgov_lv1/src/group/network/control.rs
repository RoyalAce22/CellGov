//! This module answers `net_control` requests in [`cellgov_ps3_abi::lv1::network`]. The hypervisor's console identity gives the MAC address and the wireless channel words. The model's network device has no link and no wireless adapter, and it reaches no host network.
//!
//! Facts: `hcall:net_control`, `topic:lv1.network.request_1_the_mac_address`,
//! `topic:lv1.network.request_4_the_vlan_id`.

use cellgov_diag::Gap;
use cellgov_ps3_abi::lv1::call::NET_CONTROL;
use cellgov_ps3_abi::lv1::network::{
    net_control_channels, net_control_device_r3, net_control_handler, net_control_negotiation_r3,
    net_control_privileged, net_control_receive_mode_r3, net_control_request_range_r3,
    net_control_vlan_id, transceiver_has_port_object, ChannelAnswer, PortFlags, VlanAnswer,
    VlanFields, CONSOLE_PORT_FLAGS, CONSOLE_VLAN_FIELDS, NET_CONTROL_GET_CHANNELS,
    NET_CONTROL_GET_HARDWARE_VALUE, NET_CONTROL_GET_MAC_ADDRESS, NET_CONTROL_GET_PORT_STATUS,
    NET_CONTROL_GET_VLAN_ID, NET_CONTROL_HARDWARE_VALUE_SWITCH,
    NET_CONTROL_HARDWARE_VALUE_TRANSCEIVER, NET_CONTROL_ILLEGAL_INPUT_R3, NET_CONTROL_NO_DATA_R3,
    NET_CONTROL_NO_PRIVILEGE_R3, NET_CONTROL_PORT_MAX, NET_CONTROL_PORT_STATUS_NO_LINK,
    NET_CONTROL_PRIVILEGE_MASK, NET_CONTROL_RECEIVE_MODE_REQUEST, NET_CONTROL_SET_IP_ADDRESS,
    NET_CONTROL_SET_NEGOTIATION_MODE, NET_CONTROL_UNSUPPORTED_R3, NET_CONTROL_WAKE_ON_LAN,
    NET_CONTROL_WIRELESS_ADDRESS_REQUEST, NET_CONTROL_WIRELESS_COMMAND_FIRST,
    NET_CONTROL_WIRELESS_COMMAND_LAST, NET_CONTROL_WRONG_STATE_R3,
};
use cellgov_ps3_abi::lv1::partition::LPAR_ID_GAME_OS;

use super::state_word::{state_word, StateWord};
use super::wake_on_lan::wake_on_lan;
use super::{NetworkChange, NetworkState};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, UnmodelledError};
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
            CONSOLE_SETTINGS,
        )
    },
}];

/// The values that lv1's init and repository hold for `net_control`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ControlSettings {
    /// The fields that request 4 reads.
    vlan_fields: VlanFields,
    /// The network hardware of the console.
    port_flags: PortFlags,
    /// The mask of the partitions that have the privilege.
    privilege_mask: u64,
}

/// The settings that the captures of the reference console read.
const CONSOLE_SETTINGS: ControlSettings = ControlSettings {
    vlan_fields: CONSOLE_VLAN_FIELDS,
    port_flags: CONSOLE_PORT_FLAGS,
    privilege_mask: NET_CONTROL_PRIVILEGE_MASK,
};

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a net_control at a firmware whose lv1 handler is not read");

/// The call before the partition ever opened the network device.
const DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_control before the partition opened the network device, whose state word lv1's init \
     sets",
);

/// The identifier of the Ethernet transceiver that the model serves.
///
/// CellGov chose the value, and no capture gives it. It is the identifier of
/// the Marvell 88E1118R, one of the transceivers that lv1's init accepts. The
/// value has the revision 0 in bits 3:0, because no source gives the revision.
///
/// U-Boot `drivers/net/phy/marvell.c` gives the 88E1118R this identifier
/// with a mask that leaves out the revision.
///
/// Facts: `topic:lv1.network.requests_with_bit_0_set`,
/// `topic:lv1.network.request_2_the_port_status`.
const TRANSCEIVER_IDENTIFIER: u32 = 0x0141_0E40;

const _: () = assert!(transceiver_has_port_object(TRANSCEIVER_IDENTIFIER));

/// The part that [`TRANSCEIVER_IDENTIFIER`] stands in for.
const TRANSCEIVER: Gap = unmodelled("the identifier of the Ethernet transceiver");

/// A request that lv1 passes to network hardware that the model does not
/// have.
const OTHER_HARDWARE: UnmodelledError =
    UnmodelledError::new("a net_control request for a wireless adapter or a port switch");

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// lv1's own r3 with r4 to r10 cleared, and the state change of the call.
fn changed(r3: u64, change: Option<NetworkChange>) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(r3, []);
    if let Some(change) = change {
        answer.push_change(change);
    }
    HypercallDisposition::Answered(answer)
}

/// r3 = 0 with `outputs` in r4 and r5, and r6 to r10 cleared.
fn success(outputs: [u64; 2]) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::success(outputs))
}

/// Hypercall 194 sends request r5 with inputs r6 to r8 to device r4 on bus r3.
///
/// A torn-down device gets [`NET_CONTROL_WRONG_STATE_R3`].
///
/// The caller is the GameOS partition, and `settings` gives its privilege. A
/// code between the named requests gets [`NET_CONTROL_ILLEGAL_INPUT_R3`] from
/// lv1's request switch.
///
/// The model refuses these calls:
/// - a call at an unknown firmware;
/// - a call for a device that the partition has never opened;
/// - a request for hardware that the reference console does not have.
///
/// Facts: `hcall:net_control`, `topic:lv1.network.port_flags`,
/// `topic:lv1.network.privilege_mask`, `topic:lv1.network.request_function`,
/// `topic:lv1.network.state_word`, `topic:lv1.network.teardown_and_the_reopen`.
pub(crate) fn net_control(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
    network: &NetworkState,
    identity: &ConsoleIdentity,
    settings: ControlSettings,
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
    let privileged = net_control_privileged(LPAR_ID_GAME_OS, settings.privilege_mask);
    let code = request.r(5);
    if let Some(r3) = net_control_request_range_r3(code, privileged) {
        return lv1_answer(r3);
    }
    let flags = settings.port_flags;
    let selector = request.r(6);
    match code {
        NET_CONTROL_GET_MAC_ADDRESS => success([identity.mac_address, 0]),
        NET_CONTROL_GET_PORT_STATUS if selector > NET_CONTROL_PORT_MAX => {
            lv1_answer(NET_CONTROL_ILLEGAL_INPUT_R3)
        }
        NET_CONTROL_GET_PORT_STATUS => success([NET_CONTROL_PORT_STATUS_NO_LINK, 0]),
        NET_CONTROL_SET_NEGOTIATION_MODE => {
            net_control_negotiation_r3(selector, request.r(7), flags)
                .map_or_else(|| OTHER_HARDWARE.refusal(request), lv1_answer)
        }
        NET_CONTROL_GET_VLAN_ID => match net_control_vlan_id(selector, settings.vlan_fields) {
            VlanAnswer::Id(id) => success([id, 0]),
            VlanAnswer::Failed(r3) => lv1_answer(r3),
        },
        NET_CONTROL_WAKE_ON_LAN => {
            let (r3, change) = wake_on_lan(
                selector,
                request.r(7),
                request.r(8),
                privileged,
                network,
                identity,
            );
            changed(r3, change)
        }
        NET_CONTROL_GET_CHANNELS => match net_control_channels(identity.channel_words, flags) {
            ChannelAnswer::Words(words) if privileged => success(words),
            // A partition without the privilege gets the high 16 bits of the first word
            // [OFW-4.93 lv1 a:0x244BCC-0x244BE0].
            ChannelAnswer::Words([first, _]) => success([first & (0xFFFF << 48), 0]),
            ChannelAnswer::Failed(r3) => lv1_answer(r3),
        },
        NET_CONTROL_RECEIVE_MODE_REQUEST if !privileged => lv1_answer(NET_CONTROL_NO_PRIVILEGE_R3),
        NET_CONTROL_RECEIVE_MODE_REQUEST => lv1_answer(net_control_receive_mode_r3(selector)),
        NET_CONTROL_WIRELESS_ADDRESS_REQUEST
        | NET_CONTROL_WIRELESS_COMMAND_FIRST..=NET_CONTROL_WIRELESS_COMMAND_LAST => {
            if flags.wireless == 0 {
                lv1_answer(NET_CONTROL_UNSUPPORTED_R3)
            } else {
                OTHER_HARDWARE.refusal(request)
            }
        }
        NET_CONTROL_SET_IP_ADDRESS if selector == 0 => lv1_answer(NET_CONTROL_ILLEGAL_INPUT_R3),
        // lv1 tests all 64 bits and stores the low word
        // [OFW-4.93 lv1 a:0x245000-0x24500C].
        NET_CONTROL_SET_IP_ADDRESS => {
            changed(0, Some(NetworkChange::IpAddressSet(selector as u32)))
        }
        NET_CONTROL_GET_HARDWARE_VALUE => match selector {
            NET_CONTROL_HARDWARE_VALUE_SWITCH if flags.port_switch == 0 => {
                lv1_answer(NET_CONTROL_NO_DATA_R3)
            }
            NET_CONTROL_HARDWARE_VALUE_TRANSCEIVER if flags.port_switch == 0 => {
                HypercallDisposition::Answered(
                    HypercallAnswer::success([u64::from(TRANSCEIVER_IDENTIFIER)])
                        .assuming(TRANSCEIVER),
                )
            }
            NET_CONTROL_HARDWARE_VALUE_SWITCH | NET_CONTROL_HARDWARE_VALUE_TRANSCEIVER => {
                OTHER_HARDWARE.refusal(request)
            }
            _ => lv1_answer(NET_CONTROL_ILLEGAL_INPUT_R3),
        },
        _ => lv1_answer(NET_CONTROL_ILLEGAL_INPUT_R3),
    }
}

#[cfg(test)]
#[path = "tests/control_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/control_requests_tests.rs"]
mod requests_tests;

#[cfg(test)]
#[path = "tests/control_vlan_tests.rs"]
mod vlan_tests;

#[cfg(test)]
#[path = "tests/control_vlan_fields_tests.rs"]
mod vlan_fields_tests;

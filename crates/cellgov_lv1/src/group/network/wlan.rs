//! Hypercall 196, `net_driver_wlan_eurus_proxy`: a partition gives lv1 its
//! buffer for the commands and events of the wireless adapter.
//!
//! The model's console has no wireless adapter, so lv1 keeps no buffer; see
//! [`cellgov_ps3_abi::lv1::network`].

use cellgov_ps3_abi::lv1::call::NET_DRIVER_WLAN_EURUS_PROXY;
use cellgov_ps3_abi::lv1::network::{
    net_control_privileged, wlan_guard_r3, wlan_handlers, PortFlags, CONSOLE_PORT_FLAGS,
    NET_CONTROL_PRIVILEGE_MASK,
};
use cellgov_ps3_abi::lv1::partition::LPAR_ID_GAME_OS;

use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::identity::ConsoleIdentity;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: NET_DRIVER_WLAN_EURUS_PROXY,
    name: "net_driver_wlan_eurus_proxy",
    cost: None,
    handler: |request, input| {
        wlan_proxy(request, input.firmware, input.identity, CONSOLE_PORT_FLAGS)
    },
}];

/// The call at a firmware whose handler no lv1 image read shows.
const PROXY_UNREAD_FIRMWARE: UnmodelledError = UnmodelledError::new(
    "a net_driver_wlan_eurus_proxy at a firmware whose lv1 handler is not read",
);

/// The call on a console whose network device has no MAC address.
const PROXY_NO_MAC_ADDRESS: UnmodelledError = UnmodelledError::new(
    "a net_driver_wlan_eurus_proxy on a console with a MAC address of 0, whose ready byte in lv1 \
     no source gives",
);

/// The call on a console that has the adapter.
const PROXY_WIRELESS: UnmodelledError = UnmodelledError::new(
    "a net_driver_wlan_eurus_proxy for a wireless adapter, which CellGov does not model",
);

/// Hypercall 196 registers the buffer at logical partition address r3, of r4 bytes, for the
/// wireless adapter.
///
/// The caller is the GameOS partition, which has the privilege. The model takes lv1's ready byte
/// as set when `identity` has a MAC address: lv1 gives the network device one only while the byte
/// is set. The partition does not have to open the network device first.
///
/// The model refuses these calls:
/// - a call at an unknown firmware;
/// - a call on a console whose MAC address is 0;
/// - a call that passes [`wlan_guard_r3`] on a console whose `flags` have a wireless adapter.
///
/// Facts: `hcall:net_driver_wlan_eurus_proxy`, `topic:lv1.network.ready_byte`,
/// `topic:lv1.network.port_flags`, `topic:lv1.network.privilege_mask`,
/// `topic:lv1.network.4_93_kernel_s_call_of_net_driver_wlan_eurus_proxy`.
fn wlan_proxy(
    request: &HypercallRequest,
    firmware: Option<&str>,
    identity: &ConsoleIdentity,
    flags: PortFlags,
) -> HypercallDisposition {
    if firmware.and_then(wlan_handlers).is_none() {
        return PROXY_UNREAD_FIRMWARE.refusal(request);
    }
    if identity.mac_address == 0 {
        return PROXY_NO_MAC_ADDRESS.refusal(request);
    }
    let privileged = net_control_privileged(LPAR_ID_GAME_OS, NET_CONTROL_PRIVILEGE_MASK);
    match wlan_guard_r3(request.r(5), privileged, flags) {
        Some(r3) => HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [])),
        None => PROXY_WIRELESS.refusal(request),
    }
}

#[cfg(test)]
#[path = "tests/wlan_tests.rs"]
mod tests;

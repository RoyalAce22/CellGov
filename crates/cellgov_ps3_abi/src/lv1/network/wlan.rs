//! The facts of the two hypercalls of the wireless adapter.
//!
//! One hypercall sends a command to the adapter. The other hypercall gives
//! lv1 the partition's buffer for the commands of the adapter.
//!
//! Facts: `hcall:net_driver_wlan_eurus_send_command`,
//! `hcall:net_driver_wlan_eurus_proxy`, `topic:lv1.network.port_flags`,
//! `topic:lv1.network.privilege_mask`.

use super::PortFlags;
use crate::lv1::status::{zero_extended, LV1_CONDITION_NOT_SATISFIED, LV1_NO_PRIVILEGE};

/// The handlers of hypercalls 195 and 196 in one firmware's lv1.
///
/// Each handler returns 0 in r4 to r10.
///
/// Facts: `hcall:net_driver_wlan_eurus_send_command`,
/// `hcall:net_driver_wlan_eurus_proxy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WlanHandlers {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `net_driver_wlan_eurus_send_command` handler.
    pub send_command: u32,
    /// The address of the `net_driver_wlan_eurus_proxy` handler.
    pub proxy: u32,
}

/// Each firmware whose lv1 image shows the handlers, ascending.
///
/// The addresses are the entries of hypercalls 195 and 196 in the live
/// 4.93 hypercall table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const WLAN_HANDLERS: &[WlanHandlers] = &[WlanHandlers {
    firmware: "4.93",
    send_command: 0x307B48,
    proxy: 0x30793C,
}];

/// The handlers of the firmware version `firmware`, or `None` when no lv1
/// image read shows them.
pub fn wlan_handlers(firmware: &str) -> Option<&'static WlanHandlers> {
    WLAN_HANDLERS
        .iter()
        .find(|handlers| handlers.firmware == firmware)
}

/// The r3 for an r5 other than 0: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// with r5 marked [OFW-4.93 lv1 a:0x307CE8-0x307CF4]
/// [OFW-4.93 lv1 a:0x307B04-0x307B10].
pub const WLAN_R5_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The r3 for a partition without the privilege: `LV1_NO_PRIVILEGE` (-3),
/// zero-extended [OFW-4.93 lv1 a:0x307D0C-0x307D14]
/// [OFW-4.93 lv1 a:0x307B28-0x307B30].
pub const WLAN_NO_PRIVILEGE_R3: u64 = zero_extended(LV1_NO_PRIVILEGE);

/// The r3 on a console whose [`PortFlags::wireless`] is 0:
/// `LV1_CONDITION_NOT_SATISFIED` (-16), zero-extended
/// [OFW-4.93 lv1 a:0x307D1C-0x307D24] [OFW-4.93 lv1 a:0x307B38-0x307B40].
pub const WLAN_ABSENT_R3: u64 = zero_extended(LV1_CONDITION_NOT_SATISFIED);

/// The r3 of the checks that each handler makes before it checks r3 and
/// r4, or `None` for a call that passes them.
///
/// Each handler checks lv1's ready byte before all of these, and this
/// function takes that byte as set. The other checks run in this order:
/// 1. an `r5` other than 0 gets [`WLAN_R5_R3`];
/// 2. a caller that is not `privileged` gets [`WLAN_NO_PRIVILEGE_R3`];
/// 3. a console whose `flags` have no wireless adapter gets
///    [`WLAN_ABSENT_R3`].
///
/// Facts: `lv1.network.net_driver_wlan_eurus_send_command.check_order`,
/// `lv1.network.net_driver_wlan_eurus_proxy.check_order`.
pub const fn wlan_guard_r3(r5: u64, privileged: bool, flags: PortFlags) -> Option<u64> {
    if r5 != 0 {
        Some(WLAN_R5_R3)
    } else if !privileged {
        Some(WLAN_NO_PRIVILEGE_R3)
    } else if flags.wireless == 0 {
        Some(WLAN_ABSENT_R3)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "../tests/network/network_wlan_tests.rs"]
mod tests;

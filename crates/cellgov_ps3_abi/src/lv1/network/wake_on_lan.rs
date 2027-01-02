//! `net_control` request 5, wake on LAN: which packets turn the console on.
//!
//! Facts: `topic:lv1.network.request_5_wake_on_lan`.

use crate::lv1::status::{
    zero_extended, LV1_DUPLICATE_ENTRY, LV1_EMPTY, LV1_NO_ENTRY, LV1_RESOURCE_SHORTAGE,
};

/// The request code for wake on LAN, with a selector in r6 and its inputs
/// in r7 and r8 [OFW-4.93 lv1 a:0x244B68-0x244B6C]
/// [OFW-4.93 lv1 a:0x244F74-0x244F8C].
///
/// Linux `drivers/net/ethernet/toshiba/ps3_gelic_net.h` names the code
/// `GELIC_LV1_SET_WOL`.
pub const NET_CONTROL_WAKE_ON_LAN: u64 = 5;

/// What one selector of request [`NET_CONTROL_WAKE_ON_LAN`] does.
///
/// The jump table at 0x24450C gives the cases
/// [OFW-4.93 lv1 a:0x2444E8-0x24452C].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeSelector {
    /// Turns the wake by a magic packet off or on, as r8 is 0 or 1
    /// [OFW-4.93 lv1 a:0x244544-0x2445B4].
    MagicPacket,
    /// Turns the wake by a packet for the device's IPv4 address off or on,
    /// as r8 is 0 or 1 [OFW-4.93 lv1 a:0x2446CC-0x24472C].
    IpAddress,
    /// Turns the wake by a listed address off or on, as r8 is 0 or 1
    /// [OFW-4.93 lv1 a:0x24468C-0x2446C8].
    ListedAddress,
    /// Adds r7 to a list, or makes the list match every address when r8
    /// is 1 [OFW-4.93 lv1 a:0x244530-0x244534]
    /// [OFW-4.93 lv1 a:0x244620-0x244658].
    Add(WakeList),
    /// Removes r7 from a list, or empties the list when r8 is 1
    /// [OFW-4.93 lv1 a:0x2445E4-0x24461C] [OFW-4.93 lv1 a:0x24465C-0x244688].
    Remove(WakeList),
    /// Gives the packet that turned the console on
    /// [OFW-4.93 lv1 a:0x2445B8-0x2445E0].
    WakePacket,
}

/// A list of MAC addresses whose packets turn the console on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeList {
    /// The list of [`UNICAST_WAKE_ADDRESSES`] unicast addresses.
    Unicast,
    /// The list of [`MULTICAST_WAKE_ADDRESSES`] multicast addresses.
    Multicast,
}

/// The number of addresses that [`WakeList::Unicast`] holds
/// [OFW-4.93 lv1 a:0x244860-0x244868].
pub const UNICAST_WAKE_ADDRESSES: usize = 16;

/// The number of addresses that [`WakeList::Multicast`] holds
/// [OFW-4.93 lv1 a:0x2448F4-0x2448FC].
pub const MULTICAST_WAKE_ADDRESSES: usize = 4;

/// The case for the selector `selector`, or `None` for one that fails with
/// [`NET_CONTROL_ILLEGAL_INPUT_R3`](super::NET_CONTROL_ILLEGAL_INPUT_R3).
pub const fn wake_selector(selector: u64) -> Option<WakeSelector> {
    match selector {
        1 => Some(WakeSelector::MagicPacket),
        2 => Some(WakeSelector::IpAddress),
        3 => Some(WakeSelector::ListedAddress),
        4 => Some(WakeSelector::Add(WakeList::Multicast)),
        5 => Some(WakeSelector::Remove(WakeList::Multicast)),
        6 => Some(WakeSelector::Add(WakeList::Unicast)),
        7 => Some(WakeSelector::Remove(WakeList::Unicast)),
        8 => Some(WakeSelector::WakePacket),
        _ => None,
    }
}

/// The selectors that request [`NET_CONTROL_WAKE_ON_LAN`] passes for a
/// partition without the privilege: 1, 6 and 7
/// [OFW-4.93 lv1 a:0x244F54-0x244F70].
///
/// Bit `n` of the value, counted from the low bit, stands for selector `n`.
pub const WAKE_SELECTORS_WITHOUT_PRIVILEGE: u64 = 0xC2;

/// Whether the list `list` takes the address `address`.
///
/// Each list refuses these addresses:
/// - 0;
/// - an address with a bit set above the low 48;
/// - the broadcast address.
///
/// Bit 40 marks a group address. The unicast list refuses an address with
/// the bit set, and the multicast list refuses one with the bit clear
/// [OFW-4.93 lv1 a:0x244820-0x244850] [OFW-4.93 lv1 a:0x2448B4-0x2448E4].
pub const fn wake_address_is_legal(list: WakeList, address: u64) -> bool {
    let group = address & (1 << 40) != 0;
    let fits = match list {
        WakeList::Unicast => !group,
        WakeList::Multicast => group,
    };
    fits && address != 0 && address >> 48 == 0 && address != 0xFFFF_FFFF_FFFF
}

/// The r3 for an address that the list already holds:
/// `LV1_DUPLICATE_ENTRY` (-7), zero-extended
/// [OFW-4.93 lv1 a:0x244A30-0x244A3C] [OFW-4.93 lv1 a:0x244A58-0x244A60].
pub const WAKE_ADDRESS_HELD_R3: u64 = zero_extended(LV1_DUPLICATE_ENTRY);

/// The r3 for an address that a full list does not hold:
/// `LV1_RESOURCE_SHORTAGE` (-2), zero-extended
/// [OFW-4.93 lv1 a:0x244A7C-0x244A80].
pub const WAKE_LIST_FULL_R3: u64 = zero_extended(LV1_RESOURCE_SHORTAGE);

/// The r3 for the removal of an address that the list does not hold, or
/// of any address from a list that matches every address: `LV1_NO_ENTRY`
/// (-6), zero-extended [OFW-4.93 lv1 a:0x244948-0x244958]
/// [OFW-4.93 lv1 a:0x2449B8-0x2449C8] [OFW-4.93 lv1 a:0x244A28-0x244A2C].
pub const WAKE_ADDRESS_ABSENT_R3: u64 = zero_extended(LV1_NO_ENTRY);

/// The r3 of [`WakeSelector::WakePacket`] on a console that no packet
/// turned on: `LV1_EMPTY` (-10), zero-extended
/// [OFW-4.93 lv1 a:0x2445B8-0x2445C4].
pub const WAKE_PACKET_NONE_R3: u64 = zero_extended(LV1_EMPTY);

#[cfg(test)]
#[path = "../tests/network/network_control_wake_on_lan_tests.rs"]
mod tests;

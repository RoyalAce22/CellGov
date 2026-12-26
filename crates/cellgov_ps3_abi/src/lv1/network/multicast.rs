//! The multicast addresses that the network device receives.
//!
//! Facts: `hcall:net_add_multicast_address`, `hcall:net_remove_multicast_address`,
//! `topic:lv1.network.multicast_add_function`,
//! `topic:lv1.network.multicast_remove_function`.

use crate::lv1::status::{zero_extended, LV1_RESOURCE_SHORTAGE};

/// The handlers of hypercalls 185 and 186 in one firmware's lv1.
///
/// Each handler returns 0 in r4 to r10. Its bus, device and state word
/// checks give the r3 of [`network_dma_device_r3`](super::network_dma_device_r3)
/// and [`NETWORK_DMA_WRONG_STATE_R3`](super::NETWORK_DMA_WRONG_STATE_R3)
/// [OFW-4.93 lv1 a:0x3072D0-0x3072E4] [OFW-4.93 lv1 a:0x307324-0x30733C]
/// [OFW-4.93 lv1 a:0x307774-0x307788] [OFW-4.93 lv1 a:0x3077C8-0x3077E0].
///
/// Facts: `hcall:net_add_multicast_address`,
/// `hcall:net_remove_multicast_address`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetworkMulticastHandlers {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `net_add_multicast_address` handler.
    pub add: u32,
    /// The address of the `net_remove_multicast_address` handler.
    pub remove: u32,
}

/// Each firmware whose lv1 image shows the handlers, ascending.
///
/// The addresses are the entries of hypercalls 185 and 186 in the live
/// 4.93 hypercall table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const NETWORK_MULTICAST_HANDLERS: &[NetworkMulticastHandlers] = &[NetworkMulticastHandlers {
    firmware: "4.93",
    add: 0x307238,
    remove: 0x3076DC,
}];

/// The handlers of the firmware version `firmware`, or `None` when no lv1
/// image read shows them.
pub fn network_multicast_handlers(firmware: &str) -> Option<&'static NetworkMulticastHandlers> {
    NETWORK_MULTICAST_HANDLERS
        .iter()
        .find(|handlers| handlers.firmware == firmware)
}

/// The number of addresses that lv1's list holds
/// [OFW-4.93 lv1 a:0x243288-0x2432A8] [OFW-4.93 lv1 a:0x243390-0x24339C].
///
/// Linux `drivers/net/ethernet/toshiba/ps3_gelic_net.h` gives the same
/// number as `GELIC_NET_MC_COUNT_MAX`.
pub const NETWORK_MULTICAST_ADDRESSES: usize = 32;

/// The Ethernet broadcast address. An add takes it with success and does
/// not store it [OFW-4.93 lv1 a:0x243380-0x24338C]. A removal refuses it
/// with [`NETWORK_MULTICAST_ADDRESS_R3`] [OFW-4.93 lv1 a:0x243080-0x24308C].
pub const NETWORK_BROADCAST_ADDRESS: u64 = 0xFFFF_FFFF_FFFF;

/// Whether `address` is a group address: bit 40 is set, and no bit above
/// the low 48 is set [OFW-4.93 lv1 a:0x243350-0x243370]
/// [OFW-4.93 lv1 a:0x243044-0x24307C].
/// [`NETWORK_BROADCAST_ADDRESS`] is a group address.
pub const fn is_group_address(address: u64) -> bool {
    address & (1 << 40) != 0 && address >> 48 == 0
}

/// The r3 for an r6 above 1: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r6
/// marked [OFW-4.93 lv1 a:0x307400-0x307414]
/// [OFW-4.93 lv1 a:0x3078A4-0x3078B8].
pub const NETWORK_MULTICAST_R6_R3: u64 = 0x0000_0008_FFFF_FFEF;

/// The r3 for an address that [`is_group_address`] refuses:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x243360] [OFW-4.93 lv1 a:0x307440-0x307460]
/// [OFW-4.93 lv1 a:0x243054] [OFW-4.93 lv1 a:0x3078E4-0x307904].
pub const NETWORK_MULTICAST_ADDRESS_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The r3 for the removal of an address that the list does not hold, or
/// of any address from a list that matches every address: `LV1_NO_ENTRY`
/// (-6), with r5 marked [OFW-4.93 lv1 a:0x243028-0x243034]
/// [OFW-4.93 lv1 a:0x2430C0-0x2430C8] [OFW-4.93 lv1 a:0x3078EC-0x307904].
pub const NETWORK_MULTICAST_ABSENT_R3: u64 = 0x0000_0004_FFFF_FFFA;

/// The r3 for the add of an address that the list already holds:
/// `LV1_DUPLICATE_ENTRY` (-7), with r5 marked
/// [OFW-4.93 lv1 a:0x243474] [OFW-4.93 lv1 a:0x307448-0x307460].
pub const NETWORK_MULTICAST_HELD_R3: u64 = 0x0000_0004_FFFF_FFF9;

/// The r3 for the add of an address that a full list does not hold:
/// `LV1_RESOURCE_SHORTAGE` (-2), zero-extended
/// [OFW-4.93 lv1 a:0x2433D0-0x2433D8] [OFW-4.93 lv1 a:0x30744C].
pub const NETWORK_MULTICAST_FULL_R3: u64 = zero_extended(LV1_RESOURCE_SHORTAGE);

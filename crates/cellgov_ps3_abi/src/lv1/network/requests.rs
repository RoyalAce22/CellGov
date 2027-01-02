//! The `net_control` requests other than the MAC address, the VLAN id and
//! wake on LAN, and the privilege that some of them need.
//!
//! A request that fails stores no output, so r4 and r5 stay 0.
//!
//! Facts: `hcall:net_control`, `topic:lv1.network.privilege_mask`,
//! `topic:lv1.network.port_flags`.

use crate::lv1::status::{
    zero_extended, LV1_CONDITION_NOT_SATISFIED, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY,
    LV1_NO_PRIVILEGE,
};

/// The console capture of the privilege mask and of the port flags.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const NET_CONTROL_PRIVILEGE_CAPTURE: &str = "lv1_network_privilege";

/// The mask of the partitions that have the privilege, as the capture
/// [`NET_CONTROL_PRIVILEGE_CAPTURE`] reads it: the GameOS partition alone.
///
/// No lv1 code read shows what writes the repository node that holds the
/// mask.
///
/// Facts: `topic:lv1.network.privilege_mask`.
pub const NET_CONTROL_PRIVILEGE_MASK: u64 = 4;

/// Whether `mask` gives the privilege to the partition `partition`
/// [OFW-4.93 lv1 a:0x309850-0x309860].
pub const fn net_control_privileged(partition: u64, mask: u64) -> bool {
    partition < 64 && (mask >> partition) & 1 != 0
}

/// The r3 for an input that a request case fails:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x244B24-0x244B2C] [OFW-4.93 lv1 a:0x307F7C].
pub const NET_CONTROL_ILLEGAL_INPUT_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 for a request that the console's hardware does not support:
/// `LV1_CONDITION_NOT_SATISFIED` (-16), zero-extended.
pub const NET_CONTROL_UNSUPPORTED_R3: u64 = zero_extended(LV1_CONDITION_NOT_SATISFIED);

/// The r3 for a request with no data to give: `LV1_NO_ENTRY` (-6),
/// zero-extended [OFW-4.93 lv1 a:0x245014-0x245018].
pub const NET_CONTROL_NO_DATA_R3: u64 = zero_extended(LV1_NO_ENTRY);

/// The r3 for a request that needs the privilege: `LV1_NO_PRIVILEGE`
/// (-3), zero-extended [OFW-4.93 lv1 a:0x244FC0-0x244FCC]
/// [OFW-4.93 lv1 a:0x245054-0x245058].
pub const NET_CONTROL_NO_PRIVILEGE_R3: u64 = zero_extended(LV1_NO_PRIVILEGE);

/// The bytes of the network device's global object that tell which network
/// hardware the console has.
///
/// Facts: `topic:lv1.network.port_flags`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortFlags {
    /// The byte at [`PORT_FLAGS_WIRELESS_OFFSET`]. It is not 0 on a
    /// console whose wireless adapter the network device drives.
    pub wireless: u8,
    /// The byte at [`PORT_FLAGS_SWITCH_OFFSET`]. It is not 0 on a console
    /// whose Ethernet port object has four ports.
    pub port_switch: u8,
    /// The bytes at [`PORT_FLAGS_SETTABLE_OFFSET`], one for each port from
    /// 0. Request [`NET_CONTROL_SET_NEGOTIATION_MODE`] fails a port whose
    /// byte is 0.
    pub settable: [u8; 3],
}

/// The offset in the global object of [`PortFlags::wireless`]
/// [OFW-4.93 lv1 a:0x244B80].
pub const PORT_FLAGS_WIRELESS_OFFSET: u64 = 24;

/// The offset in the global object of [`PortFlags::port_switch`]
/// [OFW-4.93 lv1 a:0x2450C0].
pub const PORT_FLAGS_SWITCH_OFFSET: u64 = 25;

/// The offset in the global object of [`PortFlags::settable`]
/// [OFW-4.93 lv1 a:0x243BAC-0x243BB0].
pub const PORT_FLAGS_SETTABLE_OFFSET: u64 = 28;

/// The port flags of the reference console, as the capture
/// [`NET_CONTROL_PRIVILEGE_CAPTURE`] reads them.
pub const CONSOLE_PORT_FLAGS: PortFlags = PortFlags {
    wireless: 0,
    port_switch: 0,
    settable: [0, 0, 1],
};

/// The request code that gives the link status of the port in r6
/// [OFW-4.93 lv1 a:0x244CA4-0x244CB0].
///
/// Linux `drivers/net/ethernet/toshiba/ps3_gelic_net.h` names the code
/// `GELIC_LV1_GET_ETH_PORT_STATUS`.
pub const NET_CONTROL_GET_PORT_STATUS: u64 = 2;

/// The largest port that request [`NET_CONTROL_GET_PORT_STATUS`] passes,
/// unsigned [OFW-4.93 lv1 a:0x244CAC-0x244CB0].
pub const NET_CONTROL_PORT_MAX: u64 = 2;

/// The status that request [`NET_CONTROL_GET_PORT_STATUS`] gives in r4 for
/// a port with no link.
///
/// Facts: `topic:lv1.network.request_2_the_port_status`.
pub const NET_CONTROL_PORT_STATUS_NO_LINK: u64 = 0;

/// The request code that sets the negotiation mode r7 of the port in the
/// low word of r6 [OFW-4.93 lv1 a:0x244B58-0x244B5C]
/// [OFW-4.93 lv1 a:0x244D94-0x244D9C].
///
/// Linux `drivers/net/ethernet/toshiba/ps3_gelic_net.h` names the code
/// `GELIC_LV1_SET_NEGOTIATION_MODE`.
pub const NET_CONTROL_SET_NEGOTIATION_MODE: u64 = 3;

/// The modes that request [`NET_CONTROL_SET_NEGOTIATION_MODE`] passes on a
/// console with three ports, ascending.
///
/// Both classes of port object with three ports have this set
/// [OFW-4.93 lv1 a:0x23FC04-0x23FD3C] [OFW-4.93 lv1 a:0x2419F8-0x241B28].
pub const NEGOTIATION_MODES: [u64; 7] = [0, 4, 0x10, 0x12, 0x20, 0x22, 0x42];

/// The r3 of request [`NET_CONTROL_SET_NEGOTIATION_MODE`] for the port
/// `port` and the mode `mode`, or `None` when no lv1 code read gives it for
/// `flags`.
///
/// The case keeps the low word of `port`. It fails these inputs with
/// [`NET_CONTROL_ILLEGAL_INPUT_R3`]:
/// - a port above [`NET_CONTROL_PORT_MAX`];
/// - a port whose [`PortFlags::settable`] byte is 0;
/// - a mode that [`NEGOTIATION_MODES`] does not hold.
///
/// For any other input it writes the Ethernet controller's registers and
/// returns 0.
///
/// Facts: `topic:lv1.network.request_3_the_negotiation_mode`.
pub const fn net_control_negotiation_r3(port: u64, mode: u64, flags: PortFlags) -> Option<u64> {
    let port = port as u32 as usize;
    if port >= flags.settable.len() || flags.settable[port] == 0 {
        return Some(NET_CONTROL_ILLEGAL_INPUT_R3);
    }
    if flags.wireless != 0 || flags.port_switch != 0 {
        return None;
    }
    let mut index = 0;
    while index < NEGOTIATION_MODES.len() {
        if NEGOTIATION_MODES[index] == mode {
            return Some(0);
        }
        index += 1;
    }
    Some(NET_CONTROL_ILLEGAL_INPUT_R3)
}

/// The request code that gives the wireless channel words
/// [OFW-4.93 lv1 a:0x244B70-0x244B78].
///
/// Linux `drivers/net/ethernet/toshiba/ps3_gelic_net.h` names the code
/// `GELIC_LV1_GET_CHANNEL`.
pub const NET_CONTROL_GET_CHANNELS: u64 = 6;

/// The answer of request [`NET_CONTROL_GET_CHANNELS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelAnswer {
    /// r3 = 0, with both channel words for a partition with the privilege.
    /// Another partition gets the high 16 bits of the first word and 0
    /// [OFW-4.93 lv1 a:0x244BCC-0x244BE0].
    Words([u64; 2]),
    /// This r3. The case stores no output.
    Failed(u64),
}

/// The answer of request [`NET_CONTROL_GET_CHANNELS`] for the channel words
/// `words` on a console with `flags`.
///
/// `words` are the two words that lv1 gets with the console's MAC address.
/// lv1 marks two words of 0 as absent, and an absent pair fails with
/// [`NET_CONTROL_NO_DATA_R3`]. Two words of all ones are the mark itself.
/// The high 16 bits of the first word are the mask of the available
/// channels.
///
/// The request first fails with [`NET_CONTROL_UNSUPPORTED_R3`] on a console
/// whose `flags` have a port switch and no wireless adapter.
///
/// Facts: `topic:lv1.network.request_6_the_channels`.
pub const fn net_control_channels(words: [u64; 2], flags: PortFlags) -> ChannelAnswer {
    if flags.wireless == 0 && flags.port_switch != 0 {
        return ChannelAnswer::Failed(NET_CONTROL_UNSUPPORTED_R3);
    }
    match words {
        [0, 0] | [u64::MAX, u64::MAX] => ChannelAnswer::Failed(NET_CONTROL_NO_DATA_R3),
        words => ChannelAnswer::Words(words),
    }
}

/// The request code that the kernel sends with an address and a doubleword
/// of four halfwords [OFW-4.93 lv2_kernel a:0x80000000000A27B4-0x80000000000A27FC].
///
/// No source names the code. It fails with [`NET_CONTROL_UNSUPPORTED_R3`]
/// when [`PortFlags::wireless`] is 0 [OFW-4.93 lv1 a:0x244BE4-0x244BF8].
pub const NET_CONTROL_WIRELESS_ADDRESS_REQUEST: u64 = 7;

/// The request code that sets or clears a bit of an Ethernet controller
/// register that the receive DMA start also sets
/// [OFW-4.93 lv1 a:0x244C64-0x244C68]. No source names the code.
pub const NET_CONTROL_RECEIVE_MODE_REQUEST: u64 = 8;

/// The r3 of request [`NET_CONTROL_RECEIVE_MODE_REQUEST`] for `mode` from a
/// partition with the privilege.
///
/// The modes 0 and 2 clear and set the bit, and return 0. The mode 1 fails
/// with `LV1_NOT_IMPLEMENTED` (-20)
/// [OFW-4.93 lv1 a:0x244FD0-0x244FFC] [OFW-4.93 lv1 a:0x245070-0x245080].
///
/// Facts: `topic:lv1.network.request_8_the_receive_mode`.
pub const fn net_control_receive_mode_r3(mode: u64) -> u64 {
    match mode {
        0 | 2 => 0,
        1 => super::NET_CONTROL_NOT_IMPLEMENTED_R3,
        _ => NET_CONTROL_ILLEGAL_INPUT_R3,
    }
}

/// The first of the three request codes for the wireless adapter's command
/// interface [OFW-4.93 lv1 a:0x244C6C-0x244C8C].
///
/// Each of the three fails with [`NET_CONTROL_UNSUPPORTED_R3`] until lv1
/// starts the adapter. lv1 starts it only on a console whose
/// [`PortFlags::wireless`] is not 0.
///
/// Linux `drivers/net/ethernet/toshiba/ps3_gelic_net.h` names the three
/// `GELIC_LV1_POST_WLAN_CMD`, `GELIC_LV1_GET_WLAN_CMD_RESULT` and
/// `GELIC_LV1_GET_WLAN_EVENT`.
///
/// Facts: `topic:lv1.network.requests_9_to_11_the_wireless_adapter`.
pub const NET_CONTROL_WIRELESS_COMMAND_FIRST: u64 = 9;

/// The last of the request codes that start at
/// [`NET_CONTROL_WIRELESS_COMMAND_FIRST`] [OFW-4.93 lv1 a:0x244B1C-0x244B20].
pub const NET_CONTROL_WIRELESS_COMMAND_LAST: u64 = 11;

/// The request code that keeps the low word of r6 as the IPv4 address of
/// the wake on LAN address request. An r6 of 0 fails with
/// [`NET_CONTROL_ILLEGAL_INPUT_R3`] [OFW-4.93 lv1 a:0x245000-0x245010].
pub const NET_CONTROL_SET_IP_ADDRESS: u64 = 0x8000_0000_0000_0001;

/// The request code that gives one hardware value for the selector in r6
/// [OFW-4.93 lv1 a:0x244B08-0x244B18].
///
/// Facts: `topic:lv1.network.requests_with_bit_0_set`.
pub const NET_CONTROL_GET_HARDWARE_VALUE: u64 = 0x8000_0000_0000_0002;

/// The selector of request [`NET_CONTROL_GET_HARDWARE_VALUE`] for the port
/// switch's value. It fails with [`NET_CONTROL_NO_DATA_R3`] when
/// [`PortFlags::port_switch`] is 0 [OFW-4.93 lv1 a:0x245084-0x245094].
pub const NET_CONTROL_HARDWARE_VALUE_SWITCH: u64 = 0;

/// The selector of request [`NET_CONTROL_GET_HARDWARE_VALUE`] for the
/// identifier of the Ethernet transceiver
/// [OFW-4.93 lv1 a:0x245038-0x245048]. The request fails a larger selector
/// with [`NET_CONTROL_ILLEGAL_INPUT_R3`].
pub const NET_CONTROL_HARDWARE_VALUE_TRANSCEIVER: u64 = 1;

/// Whether lv1's init makes a port object for the Ethernet transceiver with
/// the identifier `identifier`, on a console with three ports.
///
/// Facts: `topic:lv1.network.request_2_the_port_status`.
pub const fn transceiver_has_port_object(identifier: u32) -> bool {
    let model = (identifier >> 4) & 0x3F;
    match identifier >> 10 {
        0x5043 => matches!(model, 0x1D | 0x24 | 0x28 | 0x29),
        0x50EF => true,
        _ => false,
    }
}

#[cfg(test)]
#[path = "../tests/network/network_control_requests_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/network/network_control_privilege_console_tests.rs"]
mod privilege_console_tests;

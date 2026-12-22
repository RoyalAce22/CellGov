//! The facts of the network device hypercalls.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! Facts: `docs/reference/facts/lv1/network.md`, one section for each
//! hypercall.

use super::status::{
    zero_extended, LV1_DUPLICATE_ENTRY, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NOT_IMPLEMENTED,
    LV1_NO_ENTRY, LV1_WRONG_STATE,
};
use super::storage::STORAGE_DEVICE_ID_MAX;
use super::storage_registration::registration;

/// The handler of hypercall 191 in one firmware's lv1.
///
/// The handler returns 0 in r4 to r10. A call that passes every check
/// keeps the indicator's address and writes no byte at it.
///
/// Facts: `docs/reference/facts/lv1/network.md`, sections
/// `net_set_interrupt_status_indicator` and `The registration`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusIndicatorHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `net_set_interrupt_status_indicator` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 191 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const STATUS_INDICATOR_HANDLERS: &[StatusIndicatorHandler] = &[StatusIndicatorHandler {
    firmware: "4.93",
    handler: 0x308204,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn status_indicator_handler(firmware: &str) -> Option<&'static StatusIndicatorHandler> {
    STATUS_INDICATOR_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The largest bus id that the handler's first check passes, unsigned
/// [OFW-4.93 lv1 a:0x30829C-0x3082A0].
pub const STATUS_INDICATOR_BUS_MAX: u64 = 4;

/// The bus id of the network device [OFW-4.93 lv1 a:0x3082A4-0x3082A8].
pub const STATUS_INDICATOR_BUS: u64 = 1;

/// The device id of the network device on [`STATUS_INDICATOR_BUS`]
/// [OFW-4.93 lv1 a:0x3082AC-0x3082B0].
pub const STATUS_INDICATOR_DEVICE: u64 = 0;

/// The alignment of an indicator address. The handler refuses an r5 with
/// one of its low 3 bits set [OFW-4.93 lv1 a:0x3083FC-0x308404].
pub const STATUS_INDICATOR_ALIGN: u64 = 8;

/// The r3 for a bus id above [`STATUS_INDICATOR_BUS_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3 marked
/// [OFW-4.93 lv1 a:0x3084B0-0x3084BC].
///
/// As with `allocate_memory`, bit 32 marks r3, bit 33 r4, bit 34 r5 and
/// bit 35 r6.
pub const STATUS_INDICATOR_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 for a bus id other than [`STATUS_INDICATOR_BUS`] that passes
/// the range check: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x3083E8-0x3083F4].
pub const STATUS_INDICATOR_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 for a device id other than [`STATUS_INDICATOR_DEVICE`] on
/// [`STATUS_INDICATOR_BUS`]: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x308334-0x308340].
pub const STATUS_INDICATOR_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 for a network device whose state word is not 2:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x308300-0x308308].
///
/// `open_device` of the network device sets the state word to 2.
///
/// Facts: `docs/reference/facts/lv1/network.md`, section `The state word`.
pub const STATUS_INDICATOR_WRONG_STATE_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The state word that lv1's teardown stores in the network device's
/// object [OFW-4.93 lv1 a:0x23E0F8-0x23E108].
///
/// The object stays after a close. `net_set_interrupt_status_indicator`,
/// `net_control` and `net_set_interrupt_mask` then read this word and
/// fail with their wrong-state r3. The teardown also stores 0 in the mask
/// and removes the indicator. A later `open_device` sets the state word
/// to 2, and the mask stays 0 with no indicator set.
///
/// Facts: `docs/reference/facts/lv1/network.md`, section
/// `The teardown and the reopen`.
pub const TORN_DOWN_STATE_WORD: u32 = 3;

/// The r3 for an r6 other than 0: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// with r6 marked [OFW-4.93 lv1 a:0x3083CC-0x3083E0].
pub const STATUS_INDICATOR_R6_R3: u64 = 0x0000_0008_FFFF_FFEF;

/// The r3 for an indicator address that fails a check:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x308408-0x308414].
///
/// The address fails in these cases:
/// - it is not a multiple of [`STATUS_INDICATOR_ALIGN`];
/// - no memory region of the partition holds it
///   [OFW-4.93 lv1 a:0x308450-0x308458];
/// - the region's class is not the class of the TOC slot at r2 - 1816
///   [OFW-4.93 lv1 a:0x30845C-0x30846C];
/// - the region holds no page object [OFW-4.93 lv1 a:0x308470-0x308478].
pub const STATUS_INDICATOR_ADDRESS_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The r3 for a call while an indicator is set: `LV1_DUPLICATE_ENTRY`
/// (-7), zero-extended [OFW-4.93 lv1 a:0x30848C-0x3084AC].
pub const STATUS_INDICATOR_SET_R3: u64 = zero_extended(LV1_DUPLICATE_ENTRY);

/// The r3 of the handler's bus and device checks for device `device` of
/// bus `bus`, or `None` when the network device passes them.
///
/// The checks run in this order:
/// 1. a bus id above [`STATUS_INDICATOR_BUS_MAX`] gets
///    [`STATUS_INDICATOR_BUS_RANGE_R3`];
/// 2. a bus id other than [`STATUS_INDICATOR_BUS`] gets
///    [`STATUS_INDICATOR_NO_BUS_R3`];
/// 3. a device id other than [`STATUS_INDICATOR_DEVICE`] gets
///    [`STATUS_INDICATOR_NO_DEVICE_R3`].
pub const fn status_indicator_device_r3(bus: u64, device: u64) -> Option<u64> {
    if bus > STATUS_INDICATOR_BUS_MAX {
        Some(STATUS_INDICATOR_BUS_RANGE_R3)
    } else if bus != STATUS_INDICATOR_BUS {
        Some(STATUS_INDICATOR_NO_BUS_R3)
    } else if device != STATUS_INDICATOR_DEVICE {
        Some(STATUS_INDICATOR_NO_DEVICE_R3)
    } else {
        None
    }
}

/// The handler of hypercall 197 in one firmware's lv1.
///
/// The handler returns 0 in r4 to r10. No input of the call selects the
/// allocation failure of the port connect function.
///
/// Facts: `docs/reference/facts/lv1/network.md`, sections
/// `connect_interrupt_event_receive_port` and `The port connect function`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterruptPortHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `connect_interrupt_event_receive_port` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 197 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const INTERRUPT_PORT_HANDLERS: &[InterruptPortHandler] = &[InterruptPortHandler {
    firmware: "4.93",
    handler: 0x305CF0,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn interrupt_port_handler(firmware: &str) -> Option<&'static InterruptPortHandler> {
    INTERRUPT_PORT_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 for a bus id above [`STATUS_INDICATOR_BUS_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3 marked
/// [OFW-4.93 lv1 a:0x305E40-0x305E4C].
pub const INTERRUPT_PORT_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 for bus id 0: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x236420-0x236424] [OFW-4.93 lv1 a:0x236AFC-0x236B18].
pub const INTERRUPT_PORT_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 when the calling partition did not open the network device:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x236534-0x236538] [OFW-4.93 lv1 a:0x236AFC-0x236B08].
///
/// Facts: `docs/reference/facts/lv1/network.md`, section `The access check`.
pub const INTERRUPT_PORT_NOT_OPEN_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 for an r6 other than 0: `LV1_NO_ENTRY` (-6), with r6 marked
/// [OFW-4.93 lv1 a:0x236AB4-0x236AE0].
pub const INTERRUPT_PORT_R6_R3: u64 = 0x0000_0008_FFFF_FFFA;

/// The r3 for a call while a port holds the network device's interrupt:
/// `LV1_BUSY` (-9), with r6 marked [OFW-4.93 lv1 a:0x236BD8-0x236BE4].
pub const INTERRUPT_PORT_BUSY_R3: u64 = 0x0000_0008_FFFF_FFF7;

/// The r3 for a port id that names no port: `LV1_NO_ENTRY` (-6), with r5
/// marked [OFW-4.93 lv1 a:0x236BEC-0x236BF8].
pub const INTERRUPT_PORT_NO_PORT_R3: u64 = 0x0000_0004_FFFF_FFFA;

/// The r3 for a device id of bus 4 above 6, other than -1:
/// `LV1_NO_ENTRY` (-6), with r4 marked [OFW-4.93 lv1 a:0x236464-0x236474]
/// [OFW-4.93 lv1 a:0x236AFC-0x236B1C].
pub const STORAGE_PORT_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 when the calling partition did not open the storage bus or the
/// storage device: `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x236534-0x236538] [OFW-4.93 lv1 a:0x236AFC-0x236B08].
///
/// Facts: `docs/reference/facts/lv1/network.md`, sections
/// `The storage bus's interrupt port` and `A storage device's interrupt port`.
pub const STORAGE_PORT_NOT_OPEN_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 for a storage bus call with an r6 other than 0: `LV1_NO_ENTRY`
/// (-6), with r6 marked [OFW-4.93 lv1 a:0x236994-0x236998]
/// [OFW-4.93 lv1 a:0x236AB4-0x236AE0].
pub const STORAGE_PORT_R6_R3: u64 = 0x0000_0008_FFFF_FFFA;

/// The r3 when the storage connect returns -6: `LV1_NO_ENTRY`, with r5
/// marked [OFW-4.93 lv1 a:0x2369C0-0x2369C4]
/// [OFW-4.93 lv1 a:0x236BA0-0x236BAC].
pub const STORAGE_PORT_NO_PORT_R3: u64 = 0x0000_0004_FFFF_FFFA;

/// The r3 when the storage connect returns -9: `LV1_BUSY`, with r6 marked
/// [OFW-4.93 lv1 a:0x2369C8-0x2369D0] [OFW-4.93 lv1 a:0x236B8C-0x236B98].
pub const STORAGE_PORT_BUSY_R3: u64 = 0x0000_0008_FFFF_FFF7;

/// The first port id outside segment 0 of the partition's object table.
///
/// Segment 0 holds the ids below 1 << the table's word at +32
/// [OFW-4.93 lv1 a:0x255348-0x255370]. The capture
/// [`NETWORK_PORT_CAPTURE`] reads 6 in that word after the 4.93 boot.
/// The storage connect does not refuse a port id at or above this limit
/// at its null-object check.
///
/// Facts: `docs/reference/facts/lv1/network.md`, section `The storage connect`.
///
/// [`NETWORK_PORT_CAPTURE`]: super::event_port::NETWORK_PORT_CAPTURE
pub const STORAGE_PORT_ID_LIMIT: u64 = 64;

/// Whether CellGov read the path of a storage device's interrupt port for
/// device `device` of bus 4 at the firmware version `firmware`.
///
/// The read covers each device of the bus table of [`registration`] at
/// `firmware`. The capture
/// [`super::device_bus::STORAGE_DEVICE_OPEN_CAPTURE`] reads the method
/// table of each 4.93 device. A storage device gets the answers of the
/// storage bus, in the same order, for its slot that holds the caller's
/// partition.
///
/// Facts: `docs/reference/facts/lv1/network.md`, section
/// `A storage device's interrupt port`.
pub fn storage_device_port_read(firmware: &str, device: u64) -> bool {
    device <= STORAGE_DEVICE_ID_MAX
        && registration(firmware).is_some_and(|table| table.device(device).is_some())
}

/// The handler of hypercall 198 in one firmware's lv1.
///
/// The handler returns 0 in r4 to r10. A call that fails the access check
/// gets the r3 of `connect_interrupt_event_receive_port`:
/// - bus 0 gets [`INTERRUPT_PORT_NO_BUS_R3`];
/// - a partition that did not open the network device gets
///   [`INTERRUPT_PORT_NOT_OPEN_R3`];
/// - a device id of bus 4 above 6, other than -1, gets
///   [`STORAGE_PORT_NO_DEVICE_R3`];
/// - a partition that did not open the storage bus or storage device gets
///   [`STORAGE_PORT_NOT_OPEN_R3`].
///
/// Facts: `docs/reference/facts/lv1/network.md`, section
/// `disconnect_interrupt_event_receive_port`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisconnectPortHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `disconnect_interrupt_event_receive_port`
    /// handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 198 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const DISCONNECT_PORT_HANDLERS: &[DisconnectPortHandler] = &[DisconnectPortHandler {
    firmware: "4.93",
    handler: 0x305B8C,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn disconnect_port_handler(firmware: &str) -> Option<&'static DisconnectPortHandler> {
    DISCONNECT_PORT_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `disconnect_interrupt_event_receive_port` for a bus id above
/// [`STATUS_INDICATOR_BUS_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with
/// r3 marked [OFW-4.93 lv1 a:0x305CDC-0x305CE8].
pub const DISCONNECT_PORT_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 of `disconnect_interrupt_event_receive_port` for an r6 other
/// than 0: `LV1_NO_ENTRY` (-6), with r6 marked
/// [OFW-4.93 lv1 a:0x236854-0x236880].
pub const DISCONNECT_PORT_INTERRUPT_R3: u64 = 0x0000_0008_FFFF_FFFA;

/// The r3 of `disconnect_interrupt_event_receive_port` for a port id that
/// names no connected port: `LV1_NO_ENTRY` (-6), with r5 marked
/// [OFW-4.93 lv1 a:0x2368F4-0x236900].
pub const DISCONNECT_PORT_NO_PORT_R3: u64 = 0x0000_0004_FFFF_FFFA;

/// The handler of hypercall 194 in one firmware's lv1.
///
/// The handler returns 0 in r6 to r10. A call that fails before the
/// request function also gets 0 in r4 and r5.
///
/// Facts: `docs/reference/facts/lv1/network.md`, section `net_control`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetControlHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `net_control` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 194 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const NET_CONTROL_HANDLERS: &[NetControlHandler] = &[NetControlHandler {
    firmware: "4.93",
    handler: 0x307D2C,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn net_control_handler(firmware: &str) -> Option<&'static NetControlHandler> {
    NET_CONTROL_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The console capture of the network device's flag byte and state word
/// that `net_control` reads.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis. The capture reads 1 in the flag byte at +0 of
/// the device's object, and 2 in the state word. No lv1 code read stores
/// the flag byte.
///
/// Facts: `docs/reference/facts/lv1/network.md`, section `The request function`.
pub const NET_CONTROL_CAPTURE: &str = "lv1_network_control";

/// The largest bus id that the handler's first check passes, unsigned
/// [OFW-4.93 lv1 a:0x307DD4-0x307DD8].
pub const NET_CONTROL_BUS_MAX: u64 = 4;

/// The bus id of the network device [OFW-4.93 lv1 a:0x307DDC-0x307DE0].
pub const NET_CONTROL_BUS: u64 = 1;

/// The device id of the network device on [`NET_CONTROL_BUS`]
/// [OFW-4.93 lv1 a:0x307DE4-0x307DE8].
pub const NET_CONTROL_DEVICE: u64 = 0;

/// The r3 for a bus id above [`NET_CONTROL_BUS_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3 marked
/// [OFW-4.93 lv1 a:0x307FB0-0x307FBC].
pub const NET_CONTROL_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 for a bus id other than [`NET_CONTROL_BUS`] that passes the
/// range check: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x307F0C-0x307F18].
pub const NET_CONTROL_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 for a device id other than [`NET_CONTROL_DEVICE`] on
/// [`NET_CONTROL_BUS`]: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x307E6C-0x307E78].
pub const NET_CONTROL_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 for a network device whose state word is not 2:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x307E38-0x307E40].
pub const NET_CONTROL_WRONG_STATE_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The largest request code that the request check passes for a
/// partition without the privilege bit, unsigned
/// [OFW-4.93 lv1 a:0x307F40-0x307F48]. The smallest is 1.
pub const NET_CONTROL_REQUEST_MAX: u64 = 11;

/// The largest request code that the request check passes for a
/// partition with the privilege bit, unsigned
/// [OFW-4.93 lv1 a:0x307F84-0x307F98]. The smallest is 1.
pub const NET_CONTROL_PRIVILEGED_REQUEST_MAX: u64 = 0x8000_0000_0000_0002;

/// The r3 for a request code that fails the request check:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x307F9C-0x307FA8].
pub const NET_CONTROL_REQUEST_RANGE_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The r3 for a device whose byte at +0 is 0: `LV1_NOT_IMPLEMENTED`
/// (-20), zero-extended [OFW-4.93 lv1 a:0x245114]
/// [OFW-4.93 lv1 a:0x307F7C].
pub const NET_CONTROL_NOT_IMPLEMENTED_R3: u64 = zero_extended(LV1_NOT_IMPLEMENTED);

/// The request code that gives the device's MAC address in r4
/// [OFW-4.93 lv1 a:0x244C9C-0x244CA0] [OFW-4.93 lv1 a:0x244F9C-0x244FA4].
pub const NET_CONTROL_GET_MAC_ADDRESS: u64 = 1;

/// The bits of r4 that hold the MAC address that request
/// [`NET_CONTROL_GET_MAC_ADDRESS`] gives: the low 48, the six bytes of
/// the address in order. Linux `drivers/net/ethernet/toshiba/ps3_gelic_net.c`
/// shifts r4 left by 16 bits to take them, in `gelic_net_setup_netdev`.
pub const NET_CONTROL_MAC_ADDRESS_BITS: u32 = 48;

/// The request code that gives a VLAN id in r4 for the selector in r6
/// [OFW-4.93 lv1 a:0x244B58-0x244B74] [OFW-4.93 lv1 a:0x244DD8-0x244E10].
pub const NET_CONTROL_GET_VLAN_ID: u64 = 4;

/// The largest selector that request [`NET_CONTROL_GET_VLAN_ID`] passes,
/// unsigned [OFW-4.93 lv1 a:0x244DF0-0x244DF4].
pub const NET_CONTROL_VLAN_SELECTOR_MAX: u64 = 20;

/// The r3 for a selector that request [`NET_CONTROL_GET_VLAN_ID`] fails:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x244B24-0x244B2C] [OFW-4.93 lv1 a:0x307F7C].
pub const NET_CONTROL_VLAN_SELECTOR_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of request [`NET_CONTROL_GET_VLAN_ID`] when bit 63 of the
/// doubleword at +32 of the global object is set: `LV1_NO_ENTRY` (-6),
/// zero-extended [OFW-4.93 lv1 a:0x244DE0-0x244DEC]
/// [OFW-4.93 lv1 a:0x245014-0x245018] [OFW-4.93 lv1 a:0x307F7C].
pub const NET_CONTROL_VLAN_NONE_R3: u64 = zero_extended(LV1_NO_ENTRY);

/// The bit of the doubleword at +32 of the global object that makes
/// request [`NET_CONTROL_GET_VLAN_ID`] fail with
/// [`NET_CONTROL_VLAN_NONE_R3`]: bit 63, the low bit
/// [OFW-4.93 lv1 a:0x244DE0-0x244DEC].
pub const NET_CONTROL_VLAN_NONE_BIT: u64 = 1;

/// The id that selector 5 gives when the byte at +28 of the global
/// object is 0 [OFW-4.93 lv1 a:0x244EC8-0x244ED0]
/// [OFW-4.93 lv1 a:0x244E88-0x244E8C].
pub const NET_CONTROL_VLAN_FLAG_CLEAR_ID: u64 = 294;

/// The id that selector 5 gives when the byte at +28 of the global
/// object is not 0 [OFW-4.93 lv1 a:0x244ED4-0x244EE0].
pub const NET_CONTROL_VLAN_FLAG_SET_ID: u64 = 296;

/// The console capture of the two fields of the network device's global
/// object that request [`NET_CONTROL_GET_VLAN_ID`] reads.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const NET_CONTROL_VLAN_FIELDS_CAPTURE: &str = "lv1_network_vlan_fields";

/// The offset in the global object of [`VlanFields::capability`]
/// [OFW-4.93 lv1 a:0x244DE0].
pub const NET_CONTROL_VLAN_CAPABILITY_OFFSET: u64 = 32;

/// The offset in the global object of [`VlanFields::flag`]
/// [OFW-4.93 lv1 a:0x244EC8].
pub const NET_CONTROL_VLAN_FLAG_OFFSET: u64 = 28;

/// The fields of the network device's global object that request
/// [`NET_CONTROL_GET_VLAN_ID`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VlanFields {
    /// The doubleword at [`NET_CONTROL_VLAN_CAPABILITY_OFFSET`].
    pub capability: u64,
    /// The byte at [`NET_CONTROL_VLAN_FLAG_OFFSET`].
    pub flag: u8,
}

/// The fields that the reference console's lv1 holds after the boot to
/// the XMB, as the capture [`NET_CONTROL_VLAN_FIELDS_CAPTURE`] reads them.
///
/// No lv1 code read stores either field. The capture does not show the
/// values at the time of the kernel's first request 4. With these fields,
/// request 4 fails with [`NET_CONTROL_VLAN_NONE_R3`] for each selector.
///
/// Facts: `docs/reference/facts/lv1/network.md`, section
/// `Request 4, the VLAN id`.
pub const CONSOLE_VLAN_FIELDS: VlanFields = VlanFields {
    capability: 1,
    flag: 0,
};

/// The answer of request [`NET_CONTROL_GET_VLAN_ID`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VlanAnswer {
    /// r3 = 0, with this id in r4 and 0 in r5
    /// [OFW-4.93 lv1 a:0x244C28-0x244C34].
    Id(u64),
    /// This r3. The case stores no output
    /// [OFW-4.93 lv1 a:0x244B28-0x244B54].
    Failed(u64),
}

/// The answer of request [`NET_CONTROL_GET_VLAN_ID`] for the selector
/// `selector` when the global object holds `fields`.
///
/// The case does these steps in this order:
/// 1. When `fields.capability` has [`NET_CONTROL_VLAN_NONE_BIT`] set, it
///    fails with [`NET_CONTROL_VLAN_NONE_R3`]. No other bit changes the
///    answer.
/// 2. It fails a selector that [`net_control_vlan_selector`] gives as
///    [`VlanSelector::Illegal`] with [`NET_CONTROL_VLAN_SELECTOR_R3`].
/// 3. For [`VlanSelector::Flagged`], it gives
///    [`NET_CONTROL_VLAN_FLAG_CLEAR_ID`] when `fields.flag` is 0, and
///    [`NET_CONTROL_VLAN_FLAG_SET_ID`] otherwise.
pub const fn net_control_vlan_id(selector: u64, fields: VlanFields) -> VlanAnswer {
    if fields.capability & NET_CONTROL_VLAN_NONE_BIT != 0 {
        return VlanAnswer::Failed(NET_CONTROL_VLAN_NONE_R3);
    }
    match net_control_vlan_selector(selector) {
        VlanSelector::Fixed(id) => VlanAnswer::Id(id),
        VlanSelector::Flagged if fields.flag == 0 => VlanAnswer::Id(NET_CONTROL_VLAN_FLAG_CLEAR_ID),
        VlanSelector::Flagged => VlanAnswer::Id(NET_CONTROL_VLAN_FLAG_SET_ID),
        VlanSelector::Illegal => VlanAnswer::Failed(NET_CONTROL_VLAN_SELECTOR_R3),
    }
}

/// What the switch of request [`NET_CONTROL_GET_VLAN_ID`] gives for one
/// selector when bit 63 of the capability doubleword is clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VlanSelector {
    /// The case gives this id in r4.
    Fixed(u64),
    /// The case gives 294 when the byte at +28 of the global object is 0,
    /// and 296 otherwise [OFW-4.93 lv1 a:0x244EC8-0x244EE0]
    /// [OFW-4.93 lv1 a:0x244E88-0x244E8C].
    Flagged,
    /// The case fails the selector with [`NET_CONTROL_VLAN_SELECTOR_R3`].
    Illegal,
}

/// The switch's case for the selector `selector` of request
/// [`NET_CONTROL_GET_VLAN_ID`].
///
/// The table at 0x244E14 gives these cases
/// [OFW-4.93 lv1 a:0x244E14-0x244E64]:
/// - 1 gives 292 [OFW-4.93 lv1 a:0x244EA8-0x244EB4];
/// - 2 gives 294 [OFW-4.93 lv1 a:0x244E88-0x244E94];
/// - 3 gives 295 [OFW-4.93 lv1 a:0x244E98-0x244EA4];
/// - 4 gives 291 [OFW-4.93 lv1 a:0x244EB8-0x244EC4];
/// - 5 is [`VlanSelector::Flagged`];
/// - 16 gives 288 [OFW-4.93 lv1 a:0x244EE4-0x244EF0];
/// - 17 gives 289 [OFW-4.93 lv1 a:0x244EF4-0x244F00];
/// - 18 gives 290 [OFW-4.93 lv1 a:0x244F04-0x244F10];
/// - 19 gives 261 [OFW-4.93 lv1 a:0x244F14-0x244F20];
/// - 20 gives 256 [OFW-4.93 lv1 a:0x244F24-0x244F30].
///
/// The entries for 0 and for 6 to 15 lead to the failure at 0x244B24, as
/// a selector above [`NET_CONTROL_VLAN_SELECTOR_MAX`] does.
pub const fn net_control_vlan_selector(selector: u64) -> VlanSelector {
    match selector {
        1 => VlanSelector::Fixed(292),
        2 => VlanSelector::Fixed(294),
        3 => VlanSelector::Fixed(295),
        4 => VlanSelector::Fixed(291),
        5 => VlanSelector::Flagged,
        16 => VlanSelector::Fixed(288),
        17 => VlanSelector::Fixed(289),
        18 => VlanSelector::Fixed(290),
        19 => VlanSelector::Fixed(261),
        20 => VlanSelector::Fixed(256),
        _ => VlanSelector::Illegal,
    }
}

/// The r3 of the handler's bus and device checks for device `device` of
/// bus `bus`, or `None` when the network device passes them.
///
/// The checks run in this order:
/// 1. a bus id above [`NET_CONTROL_BUS_MAX`] gets
///    [`NET_CONTROL_BUS_RANGE_R3`];
/// 2. a bus id other than [`NET_CONTROL_BUS`] gets
///    [`NET_CONTROL_NO_BUS_R3`];
/// 3. a device id other than [`NET_CONTROL_DEVICE`] gets
///    [`NET_CONTROL_NO_DEVICE_R3`].
pub const fn net_control_device_r3(bus: u64, device: u64) -> Option<u64> {
    if bus > NET_CONTROL_BUS_MAX {
        Some(NET_CONTROL_BUS_RANGE_R3)
    } else if bus != NET_CONTROL_BUS {
        Some(NET_CONTROL_NO_BUS_R3)
    } else if device != NET_CONTROL_DEVICE {
        Some(NET_CONTROL_NO_DEVICE_R3)
    } else {
        None
    }
}

/// The r3 of the handler's request check for the request code `request`,
/// or `None` when the code passes it.
///
/// The check passes a code from 1 to [`NET_CONTROL_REQUEST_MAX`]. When
/// `privileged` is true, it passes a code from 1 to
/// [`NET_CONTROL_PRIVILEGED_REQUEST_MAX`] instead. The handler takes
/// `privileged` from one bit of the mask that the function
/// [OFW-4.93 lv1 a:0x309664] gives. The index of the bit is the
/// doubleword at +80 of the object at HSPRG0 - 26600
/// [OFW-4.93 lv1 a:0x307F20-0x307F3C] [OFW-4.93 lv1 a:0x309844-0x309860].
pub const fn net_control_request_range_r3(request: u64, privileged: bool) -> Option<u64> {
    let max = if privileged {
        NET_CONTROL_PRIVILEGED_REQUEST_MAX
    } else {
        NET_CONTROL_REQUEST_MAX
    };
    if request.wrapping_sub(1) > max - 1 {
        Some(NET_CONTROL_REQUEST_RANGE_R3)
    } else {
        None
    }
}

/// The handler of hypercall 193 in one firmware's lv1.
///
/// The handler returns 0 in r4 to r10. A call that passes every check
/// stores r5 as the mask, and checks no bit of it.
///
/// Facts: `docs/reference/facts/lv1/network.md`, section
/// `net_set_interrupt_mask`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterruptMaskHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `net_set_interrupt_mask` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 193 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const INTERRUPT_MASK_HANDLERS: &[InterruptMaskHandler] = &[InterruptMaskHandler {
    firmware: "4.93",
    handler: 0x307FE0,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn interrupt_mask_handler(firmware: &str) -> Option<&'static InterruptMaskHandler> {
    INTERRUPT_MASK_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The largest bus id that the handler's first check passes, unsigned
/// [OFW-4.93 lv1 a:0x308070-0x308074].
pub const INTERRUPT_MASK_BUS_MAX: u64 = 4;

/// The bus id of the network device [OFW-4.93 lv1 a:0x308078-0x30807C].
pub const INTERRUPT_MASK_BUS: u64 = 1;

/// The device id of the network device on [`INTERRUPT_MASK_BUS`]
/// [OFW-4.93 lv1 a:0x308080-0x308084].
pub const INTERRUPT_MASK_DEVICE: u64 = 0;

/// The r3 for a bus id above [`INTERRUPT_MASK_BUS_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3 marked
/// [OFW-4.93 lv1 a:0x3081D4-0x3081E0].
pub const INTERRUPT_MASK_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 for a bus id other than [`INTERRUPT_MASK_BUS`] that passes the
/// range check: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x3081B4-0x3081C0].
pub const INTERRUPT_MASK_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 for a device id other than [`INTERRUPT_MASK_DEVICE`] on
/// [`INTERRUPT_MASK_BUS`]: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x308108-0x308114].
pub const INTERRUPT_MASK_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 for a network device whose state word is not 2:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x3080D4-0x3080DC].
pub const INTERRUPT_MASK_WRONG_STATE_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 for an r6 other than 0: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// with r6 marked [OFW-4.93 lv1 a:0x308198-0x3081AC].
pub const INTERRUPT_MASK_R6_R3: u64 = 0x0000_0008_FFFF_FFEF;

/// The r3 of the handler's bus and device checks for device `device` of
/// bus `bus`, or `None` when the network device passes them.
///
/// The checks run in this order:
/// 1. a bus id above [`INTERRUPT_MASK_BUS_MAX`] gets
///    [`INTERRUPT_MASK_BUS_RANGE_R3`];
/// 2. a bus id other than [`INTERRUPT_MASK_BUS`] gets
///    [`INTERRUPT_MASK_NO_BUS_R3`];
/// 3. a device id other than [`INTERRUPT_MASK_DEVICE`] gets
///    [`INTERRUPT_MASK_NO_DEVICE_R3`].
pub const fn interrupt_mask_device_r3(bus: u64, device: u64) -> Option<u64> {
    if bus > INTERRUPT_MASK_BUS_MAX {
        Some(INTERRUPT_MASK_BUS_RANGE_R3)
    } else if bus != INTERRUPT_MASK_BUS {
        Some(INTERRUPT_MASK_NO_BUS_R3)
    } else if device != INTERRUPT_MASK_DEVICE {
        Some(INTERRUPT_MASK_NO_DEVICE_R3)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "tests/network_status_indicator_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/network_interrupt_mask_tests.rs"]
mod interrupt_mask_tests;

#[cfg(test)]
#[path = "tests/network_interrupt_port_tests.rs"]
mod interrupt_port_tests;

#[cfg(test)]
#[path = "tests/network_storage_device_port_tests.rs"]
mod storage_device_port_tests;

#[cfg(test)]
#[path = "tests/network_disconnect_port_tests.rs"]
mod disconnect_port_tests;

#[cfg(test)]
#[path = "tests/network_control_tests.rs"]
mod control_tests;

#[cfg(test)]
#[path = "tests/network_control_console_tests.rs"]
mod control_console_tests;

#[cfg(test)]
#[path = "tests/network_control_vlan_tests.rs"]
mod control_vlan_tests;

#[cfg(test)]
#[path = "tests/network_control_vlan_console_tests.rs"]
mod control_vlan_console_tests;

#[cfg(test)]
#[path = "tests/network_control_vlan_fields_tests.rs"]
mod control_vlan_fields_tests;

#[cfg(test)]
#[path = "tests/network_control_vlan_fields_console_tests.rs"]
mod control_vlan_fields_console_tests;

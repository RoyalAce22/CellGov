//! A port of the virtual UART: its irq outlet, its parameters and its
//! traffic, through the hypercalls 162 to 166.

use crate::hw::ppu_mmu::SMALL_PAGE_LOG2;

/// The handler of hypercall 166 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualUartIrqHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `configure_virtual_uart_irq` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 166 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// r3 is the logical partition address of a 32-byte bitmap. The handler
/// returns 0 in r5 to r10, and a call that fails also gets 0 in r4. A
/// call that succeeds gets the outlet's id in r4.
///
/// The outlet takes the first free id of the partition's object table, as
/// an event receive port does. It passes each check of
/// `connect_irq_plug_ext`, and `set_spe_transition_notifier` refuses it,
/// as for an irq outlet of a logical SPE.
///
/// Facts: `hcall:configure_virtual_uart_irq`, `topic:lv1.uart.configure_step`,
/// `topic:lv1.uart.irq_outlet`.
pub const VIRTUAL_UART_IRQ_HANDLERS: &[VirtualUartIrqHandler] = &[VirtualUartIrqHandler {
    firmware: "4.93",
    handler: 0x2F2810,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn virtual_uart_irq_handler(firmware: &str) -> Option<&'static VirtualUartIrqHandler> {
    VIRTUAL_UART_IRQ_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The largest r3 that the handler looks up. It refuses an r3 above
/// 2^62 - 1, unsigned [OFW-4.93 lv1 a:0x2F289C-0x2F28A8].
pub const VIRTUAL_UART_IRQ_ADDRESS_MAX: u64 = 0x3FFF_FFFF_FFFF_FFFF;

/// The bytes of the bitmap.
///
/// The handler refuses a region with fewer than 32 bytes from r3 to its
/// end [OFW-4.93 lv1 a:0x2F2914-0x2F2924]. lv1 copies 32 bytes of its
/// shadow to the bitmap [OFW-4.93 lv1 a:0x2F1604-0x2F1620].
pub const VIRTUAL_UART_IRQ_BITMAP_BYTES: u64 = 32;

/// Whether the bitmap at `address` and its next byte are in one 4 KB page.
///
/// For a region whose base is 4 KB-aligned, such as the real mode region
/// at 0, a bitmap that passes this test passes lv1's page test for each
/// page size [OFW-4.93 lv1 a:0x2F2928-0x2F2944].
///
/// Facts: `hcall:configure_virtual_uart_irq`.
pub const fn virtual_uart_irq_bitmap_in_small_page(address: u64) -> bool {
    let page = !((1u64 << SMALL_PAGE_LOG2) - 1);
    address & page == address.wrapping_add(VIRTUAL_UART_IRQ_BITMAP_BYTES) & page
}

/// The doubleword of the virtual UART's shadow, and the bit in it, that
/// hold the interrupt of port `port`.
///
/// lv1's status function takes doubleword port / 64 and bit
/// 63 - port % 64, with bit 0 the least significant
/// [OFW-4.93 lv1 a:0x2F2214-0x2F2248].
///
/// The shadow and its count stay 0 until the partition sets an endpoint's
/// mask to a value other than 0; see [`virtual_uart_status`].
///
/// Facts: `topic:lv1.uart.shadow`, `topic:lv1.uart.interrupt_status`.
pub const fn virtual_uart_shadow_bit(port: u8) -> (u64, u64) {
    let port = port as u64;
    (port / 64, 1 << (63 - port % 64))
}

/// The r3 of `configure_virtual_uart_irq` for an r3 that no memory region
/// of the partition holds: `LV1_NO_ENTRY` (-6), with r3 marked in the high
/// word [OFW-4.93 lv1 a:0x2F2AB8-0x2F2AC4].
///
/// As with `allocate_memory`, bit 32 marks r3. The handler returns this
/// r3 in these cases:
/// - r3 is above [`VIRTUAL_UART_IRQ_ADDRESS_MAX`];
/// - no region holds r3 [OFW-4.93 lv1 a:0x2F28F8];
/// - the region has no page array.
pub const CONFIGURE_VIRTUAL_UART_IRQ_NO_REGION_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `configure_virtual_uart_irq` for a region that fails one of
/// these checks: `LV1_TYPE_MISMATCH` (-8), with r3 marked
/// [OFW-4.93 lv1 a:0x2F2ACC-0x2F2AD8]:
/// - the region's class;
/// - the [`VIRTUAL_UART_IRQ_BITMAP_BYTES`] bytes from r3 to the region's
///   end.
pub const CONFIGURE_VIRTUAL_UART_IRQ_REGION_R3: u64 = 0x0000_0001_FFFF_FFF8;

/// The r3 of `configure_virtual_uart_irq` for a bitmap whose first byte
/// and the byte after its end are in two pages:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3 marked
/// [OFW-4.93 lv1 a:0x2F2AE0-0x2F2AEC].
pub const CONFIGURE_VIRTUAL_UART_IRQ_PAGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 of `configure_virtual_uart_irq` for a partition whose virtual
/// UART already has an irq outlet: `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x2F2990-0x2F2994] [OFW-4.93 lv1 a:0x2F2A90-0x2F2A98].
pub const CONFIGURE_VIRTUAL_UART_IRQ_CONFIGURED_R3: u64 = 0x0000_0000_FFFF_FFF5;

/// The console capture of the outlet id of the 4.93 kernel's call.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the kernel addresses.
pub const VIRTUAL_UART_IRQ_OUTLET_CAPTURE: &str = "lv2_vuart_irq_outlet";

/// The `configure_virtual_uart_irq` call of the GameOS kernel's boot at
/// one firmware, and the outlet id that lv1 gave it on the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsVirtualUartIrqCall {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the call's `sc`.
    pub sc: u64,
    /// The outlet id in r4 of lv1's answer.
    pub outlet: u64,
}

/// The kernel's call for each firmware that a source gives the outlet id
/// for.
///
/// The partition's other objects decide the id, so no image read gives
/// it. The capture [`VIRTUAL_UART_IRQ_OUTLET_CAPTURE`] reads the id where
/// the kernel stores it after r3 = 0
/// [OFW-4.93 lv2_kernel a:0x8000000000017b10-0x8000000000017b20].
///
/// Facts: `topic:lv1.uart.4_93_kernel_s_call_of_configure_virtual_uart_irq`.
pub const GAME_OS_VIRTUAL_UART_IRQ_CALLS: &[GameOsVirtualUartIrqCall] =
    &[GameOsVirtualUartIrqCall {
        firmware: "4.93",
        sc: 0x8000_0000_0001_7b0c,
        outlet: 18,
    }];

/// The outlet id that lv1 gave the GameOS kernel's call at the `sc`
/// address `sc`.
///
/// The value is `None` when no source gives that id at the firmware
/// version `firmware`.
pub fn game_os_virtual_uart_outlet(firmware: &str, sc: u64) -> Option<u64> {
    GAME_OS_VIRTUAL_UART_IRQ_CALLS
        .iter()
        .find(|call| call.firmware == firmware && call.sc == sc)
        .map(|call| call.outlet)
}

/// The handler of hypercall 165 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualUartParamHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `get_virtual_uart_param` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 165 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// The handler returns 0 in r5 to r10, and a call that fails also gets 0
/// in r4. No hypercall changes a buffer size. lv1's service code can link
/// a port to another peer, or replace its endpoint, at times that no
/// image read shows. So the capture gives the sizes only at the kernel's
/// own calls; see [`GAME_OS_VIRTUAL_UART_PARAM_CALLS`].
///
/// Facts: `hcall:get_virtual_uart_param`, `topic:lv1.uart.endpoint_and_its_peer`.
pub const VIRTUAL_UART_PARAM_HANDLERS: &[VirtualUartParamHandler] = &[VirtualUartParamHandler {
    firmware: "4.93",
    handler: 0x2F3A68,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn virtual_uart_param_handler(firmware: &str) -> Option<&'static VirtualUartParamHandler> {
    VIRTUAL_UART_PARAM_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The largest port number. The worker refuses an r3 above 255, unsigned
/// [OFW-4.93 lv1 a:0x2F34E0] [OFW-4.93 lv1 a:0x2F34F8].
pub const VIRTUAL_UART_PORT_MAX: u64 = 0xFF;

/// The largest parameter id. The worker refuses an r4 above 7, unsigned
/// [OFW-4.93 lv1 a:0x2F35C4-0x2F35C8].
pub const VIRTUAL_UART_PARAM_MAX: u64 = 7;

/// The parameter id of the port's receive buffer size,
/// `PARAM_RX_BUF_SIZE` in Linux `drivers/ps3/ps3-vuart.c`.
///
/// The worker's entry for 3 reads +112 of the port's endpoint
/// [OFW-4.93 lv1 a:0x2F3758-0x2F3764].
pub const VIRTUAL_UART_PARAM_RX_BUFFER_SIZE: u64 = 3;

/// The parameter id of the port's transmit buffer size,
/// `PARAM_TX_BUF_SIZE` in Linux `drivers/ps3/ps3-vuart.c`.
///
/// The worker's entry for 5 reads +112 of the endpoint at +72 of the
/// port's endpoint: the receive buffer size of the peer that the port
/// sends to. It gives the value 0, with r3 = 0, when the port has no peer,
/// or when bits 2 to 31 of the word at +8 of the peer are 0
/// [OFW-4.93 lv1 a:0x2F37BC-0x2F3828] [OFW-4.93 lv1 a:0x2F399C-0x2F39A0].
pub const VIRTUAL_UART_PARAM_TX_BUFFER_SIZE: u64 = 5;

/// The parameter id of the count of bytes that wait in the port's transmit
/// buffer, `PARAM_TX_BYTES` in Linux `drivers/ps3/ps3-vuart.c`.
///
/// The worker's entry for 6 reads +120 of the endpoint at +72 of the
/// port's endpoint: the bytes that the partition wrote and the peer did not
/// read [OFW-4.93 lv1 a:0x2F382C-0x2F38C4] [OFW-4.93 lv1 a:0x2F37A8-0x2F37B8].
/// It gives the value 0 for a port with no peer, as for
/// [`VIRTUAL_UART_PARAM_TX_BUFFER_SIZE`]
/// [OFW-4.93 lv1 a:0x2F3994-0x2F3998].
///
/// The kernel reads the value before a send that must write each byte or
/// none [OFW-4.93 lv2_kernel a:0x8000000000016220-0x8000000000016254].
///
/// Facts: `hcall:get_virtual_uart_param`.
pub const VIRTUAL_UART_PARAM_TX_BYTES: u64 = 6;

/// The parameter id of the port's interrupt status,
/// `PARAM_INTERRUPT_STATUS` in Linux `drivers/ps3/ps3-vuart.c`.
///
/// The value holds the bits of [`virtual_uart_status`] for the endpoint
/// and its peer [OFW-4.93 lv1 a:0x2F0D00-0x2F0D7C]. It is 0 when the byte
/// at +128 of the endpoint is not 0 [OFW-4.93 lv1 a:0x2F0CC8-0x2F0CD4].
///
/// Facts: `hcall:get_virtual_uart_param`.
pub const VIRTUAL_UART_PARAM_INTERRUPT_STATUS: u64 = 7;

/// The r3 of `get_virtual_uart_param` for a port that lv1 does not hold:
/// `LV1_NO_ENTRY` (-6), with r3 marked in the high word
/// [OFW-4.93 lv1 a:0x2F3958-0x2F3968].
///
/// The worker returns this r3 in these cases:
/// - r3 is above [`VIRTUAL_UART_PORT_MAX`];
/// - the table holds no endpoint for r3.
pub const GET_VIRTUAL_UART_PARAM_NO_PORT_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `get_virtual_uart_param` for a parameter id above
/// [`VIRTUAL_UART_PARAM_MAX`]: `LV1_NO_ENTRY` (-6), with r4 marked in the
/// high word [OFW-4.93 lv1 a:0x2F35CC-0x2F35D8].
pub const GET_VIRTUAL_UART_PARAM_NO_PARAM_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The console capture of the buffer sizes of the 4.93 kernel's ports.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the kernel addresses.
pub const VIRTUAL_UART_PORT_CAPTURE: &str = "lv2_vuart_port_params";

/// A port of the GameOS partition's virtual UART at one firmware, and
/// the buffer sizes that lv1 gave the kernel's calls on the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsVirtualUartPort {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The port number in r3 of the call.
    pub port: u64,
    /// The value of [`VIRTUAL_UART_PARAM_RX_BUFFER_SIZE`].
    pub rx_buffer_size: u64,
    /// The value of [`VIRTUAL_UART_PARAM_TX_BUFFER_SIZE`].
    pub tx_buffer_size: u64,
}

/// The ports that the GameOS kernel opens, for each firmware that a source
/// gives them for, by ascending port number.
///
/// The capture [`VIRTUAL_UART_PORT_CAPTURE`] reads both sizes from the
/// kernel's records of the three ports that it opened.
pub const GAME_OS_VIRTUAL_UART_PORTS: &[GameOsVirtualUartPort] = &[
    GameOsVirtualUartPort {
        firmware: "4.93",
        port: 0,
        rx_buffer_size: 0x800,
        tx_buffer_size: 0x800,
    },
    GameOsVirtualUartPort {
        firmware: "4.93",
        port: 2,
        rx_buffer_size: 0x800,
        tx_buffer_size: 0x800,
    },
    GameOsVirtualUartPort {
        firmware: "4.93",
        port: 10,
        rx_buffer_size: 0x1000,
        tx_buffer_size: 0x1000,
    },
];

/// The GameOS partition's port `port` at the firmware version `firmware`.
///
/// The value is `None` when no source gives that port at `firmware`.
pub fn game_os_virtual_uart_port(
    firmware: &str,
    port: u64,
) -> Option<&'static GameOsVirtualUartPort> {
    GAME_OS_VIRTUAL_UART_PORTS
        .iter()
        .find(|row| row.firmware == firmware && row.port == port)
}

/// A `get_virtual_uart_param` call of the GameOS kernel's open function at
/// one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsVirtualUartParamCall {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the call's `sc`.
    pub sc: u64,
    /// The parameter id in r4 of the call.
    pub param: u64,
}

/// The kernel's calls for the buffer sizes, for each firmware that a
/// source gives them for, by ascending `sc` address.
///
/// The capture [`VIRTUAL_UART_PORT_CAPTURE`] reads lv1's answers to these
/// calls, and to no other call.
///
/// Facts: `topic:lv1.uart.4_93_kernel_s_calls_of_get_virtual_uart_param`.
pub const GAME_OS_VIRTUAL_UART_PARAM_CALLS: &[GameOsVirtualUartParamCall] = &[
    GameOsVirtualUartParamCall {
        firmware: "4.93",
        sc: 0x8000_0000_0001_7730,
        param: VIRTUAL_UART_PARAM_RX_BUFFER_SIZE,
    },
    GameOsVirtualUartParamCall {
        firmware: "4.93",
        sc: 0x8000_0000_0001_7750,
        param: VIRTUAL_UART_PARAM_TX_BUFFER_SIZE,
    },
];

/// Whether the GameOS kernel's open function asks for parameter `param` at
/// the `sc` address `sc` at the firmware version `firmware`.
pub fn is_game_os_virtual_uart_param_call(firmware: &str, sc: u64, param: u64) -> bool {
    GAME_OS_VIRTUAL_UART_PARAM_CALLS
        .iter()
        .any(|call| call.firmware == firmware && call.sc == sc && call.param == param)
}

/// The handler of hypercall 164 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualUartSetParamHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `set_virtual_uart_param` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 164 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// The handler returns 0 in r4 to r10. The two triggers and the mask of a
/// port start at 0. They return to 0 when lv1's service code puts a new
/// endpoint in the port's slot, at a time that no image read shows.
///
/// Facts: `hcall:set_virtual_uart_param`, `topic:lv1.uart.endpoint_and_its_peer`.
pub const VIRTUAL_UART_SET_PARAM_HANDLERS: &[VirtualUartSetParamHandler] =
    &[VirtualUartSetParamHandler {
        firmware: "4.93",
        handler: 0x2F4100,
    }];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn virtual_uart_set_param_handler(
    firmware: &str,
) -> Option<&'static VirtualUartSetParamHandler> {
    VIRTUAL_UART_SET_PARAM_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The parameter id of the port's transmit trigger, `PARAM_TX_TRIGGER` in
/// Linux `drivers/ps3/ps3-vuart.c`.
///
/// The worker stores r5 for this id at +136 of the endpoint
/// [OFW-4.93 lv1 a:0x2F3D0C-0x2F3D4C].
pub const VIRTUAL_UART_PARAM_TX_TRIGGER: u64 = 0;

/// The parameter id of the port's receive trigger, `PARAM_RX_TRIGGER` in
/// Linux `drivers/ps3/ps3-vuart.c`.
///
/// The worker stores r5 for this id at +144 of the endpoint
/// [OFW-4.93 lv1 a:0x2F3CFC-0x2F3D00] [OFW-4.93 lv1 a:0x2F3E58-0x2F3E94].
pub const VIRTUAL_UART_PARAM_RX_TRIGGER: u64 = 1;

/// The parameter id of the port's interrupt mask, `PARAM_INTERRUPT_MASK`
/// in Linux `drivers/ps3/ps3-vuart.c`.
///
/// The worker stores r5 for this id at +152 of the endpoint
/// [OFW-4.93 lv1 a:0x2F3DF0-0x2F3DF4] [OFW-4.93 lv1 a:0x2F3F4C-0x2F3F8C].
pub const VIRTUAL_UART_PARAM_INTERRUPT_MASK: u64 = 2;

/// The largest parameter id that `set_virtual_uart_param` sets. The
/// worker refuses an r4 above 2, unsigned
/// [OFW-4.93 lv1 a:0x2F3CFC-0x2F3D08] [OFW-4.93 lv1 a:0x2F3DF0-0x2F3DF8].
pub const VIRTUAL_UART_SET_PARAM_MAX: u64 = VIRTUAL_UART_PARAM_INTERRUPT_MASK;

/// The largest interrupt mask. The worker refuses an r5 with a bit above
/// bit 2 for the mask [OFW-4.93 lv1 a:0x2F3F40-0x2F3F48]. The status
/// bits that a mask can match are 1, 2 and 4; see [`virtual_uart_status`].
pub const VIRTUAL_UART_INTERRUPT_MASK_MAX: u64 = 7;

/// The status bit of a port whose peer's receive buffer holds no more
/// bytes than the transmit trigger: `INTERRUPT_MASK_TX` in Linux
/// `drivers/ps3/ps3-vuart.c`.
pub const VIRTUAL_UART_STATUS_TX: u64 = 1;

/// The status bit of a port whose receive buffer has no more free bytes
/// than the receive trigger: `INTERRUPT_MASK_RX` in Linux
/// `drivers/ps3/ps3-vuart.c`.
pub const VIRTUAL_UART_STATUS_RX: u64 = 2;

/// The status bit of a port with no peer that has a reference:
/// `INTERRUPT_MASK_DISCONNECT` in Linux `drivers/ps3/ps3-vuart.c`.
pub const VIRTUAL_UART_STATUS_DISCONNECT: u64 = 4;

/// The status bit of a port with a peer that has a reference. No mask
/// that lv1 accepts holds this bit.
pub const VIRTUAL_UART_STATUS_CONNECTED: u64 = 8;

/// The fields of a port's endpoint, other than the triggers, that lv1's
/// status function reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualUartTraffic {
    /// The size of the receive buffer, at +112 of the endpoint.
    pub buffer_size: u64,
    /// The bytes that the receive buffer holds, at +120 of the endpoint.
    pub buffer_count: u64,
    /// The bytes that the peer's receive buffer holds, at +120 of the
    /// peer. The value is `None` when the port has no peer with a
    /// reference.
    pub peer_count: Option<u64>,
}

/// The interrupt status that lv1's status function computes for a port
/// with `traffic` and the triggers `tx_trigger` and `rx_trigger`.
///
/// The function [OFW-4.93 lv1 a:0x2F20E4] sets these bits:
/// - [`VIRTUAL_UART_STATUS_DISCONNECT`] when the peer at +72 is 0, or the
///   peer's reference count is 0 [OFW-4.93 lv1 a:0x2F21B0-0x2F21E8];
/// - [`VIRTUAL_UART_STATUS_CONNECTED`] for a peer with a reference, and
///   [`VIRTUAL_UART_STATUS_TX`] too when the peer's count is not above
///   the transmit trigger, unsigned [OFW-4.93 lv1 a:0x2F21F4-0x2F2204]
///   [OFW-4.93 lv1 a:0x2F2380-0x2F2384];
/// - [`VIRTUAL_UART_STATUS_RX`] when the buffer size less the count is not
///   above the receive trigger, unsigned
///   [OFW-4.93 lv1 a:0x2F2208-0x2F2210] [OFW-4.93 lv1 a:0x2F2388-0x2F238C]
///   [OFW-4.93 lv1 a:0x2F2348].
///
/// lv1 computes the status after each `set_virtual_uart_param` call that
/// succeeds, and after each read and write of the port that moves one or
/// more bytes. When the byte at +128 of the endpoint is 0, and the status
/// and the mask share a bit, it sets the port's shadow bit of
/// [`virtual_uart_shadow_bit`]. Otherwise it clears that bit.
///
/// Facts: `topic:lv1.uart.interrupt_status`, `topic:lv1.uart.read_function`,
/// `topic:lv1.uart.write_function`.
pub const fn virtual_uart_status(
    traffic: VirtualUartTraffic,
    tx_trigger: u64,
    rx_trigger: u64,
) -> u64 {
    let mut status = match traffic.peer_count {
        None => VIRTUAL_UART_STATUS_DISCONNECT,
        Some(peer_count) if peer_count <= tx_trigger => {
            VIRTUAL_UART_STATUS_CONNECTED | VIRTUAL_UART_STATUS_TX
        }
        Some(_) => VIRTUAL_UART_STATUS_CONNECTED,
    };
    if traffic.buffer_size.wrapping_sub(traffic.buffer_count) <= rx_trigger {
        status |= VIRTUAL_UART_STATUS_RX;
    }
    status
}

/// The r3 of `set_virtual_uart_param` for a port that lv1 does not hold:
/// `LV1_NO_ENTRY` (-6), with r3 marked in the high word
/// [OFW-4.93 lv1 a:0x2F4038-0x2F4044].
///
/// The worker returns this r3 in these cases:
/// - r3 is above [`VIRTUAL_UART_PORT_MAX`];
/// - the table holds no endpoint for r3.
pub const SET_VIRTUAL_UART_PARAM_NO_PORT_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `set_virtual_uart_param` for a parameter id above
/// [`VIRTUAL_UART_SET_PARAM_MAX`]: `LV1_NO_ENTRY` (-6), with r4 marked in
/// the high word [OFW-4.93 lv1 a:0x2F3DF8-0x2F3E04].
pub const SET_VIRTUAL_UART_PARAM_NO_PARAM_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 of `set_virtual_uart_param` for a mask above
/// [`VIRTUAL_UART_INTERRUPT_MASK_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE`
/// (-17), with r5 marked in the high word
/// [OFW-4.93 lv1 a:0x2F40EC-0x2F40F8].
pub const SET_VIRTUAL_UART_PARAM_MASK_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The console capture of the interrupt mask that the 4.93 kernel keeps
/// for each of its ports.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the kernel addresses.
pub const VIRTUAL_UART_PORT_MASK_CAPTURE: &str = "lv2_vuart_port_mask";

/// The handler of hypercall 162 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualUartReadHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `read_virtual_uart` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 162 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// The handler returns 0 in r5 to r10, and a call that fails also gets 0
/// in r4. A call that passes the checks reads the bytes in the port's
/// receive buffer, and gets their count in r4. An empty buffer gives 0
/// bytes when the port has a peer with a reference. Without such a peer,
/// it gives `LV1_WRONG_STATE` (-11), with r3 marked
/// [OFW-4.93 lv1 a:0x2F45E0-0x2F45F0].
///
/// lv1's own code also writes to a receive buffer. Only for the service
/// ports do the image reads show which bytes; see
/// [`GAME_OS_SERVICE_PORTS`](super::GAME_OS_SERVICE_PORTS).
///
/// Facts: `hcall:read_virtual_uart`, `topic:lv1.uart.read_function`.
pub const VIRTUAL_UART_READ_HANDLERS: &[VirtualUartReadHandler] = &[VirtualUartReadHandler {
    firmware: "4.93",
    handler: 0x2F429C,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn virtual_uart_read_handler(firmware: &str) -> Option<&'static VirtualUartReadHandler> {
    VIRTUAL_UART_READ_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The largest buffer address that `read_virtual_uart` looks up. The
/// handler refuses an r4 above 2^62 - 1, unsigned
/// [OFW-4.93 lv1 a:0x2F4344-0x2F4350].
pub const VIRTUAL_UART_READ_ADDRESS_MAX: u64 = 0x3FFF_FFFF_FFFF_FFFF;

/// The r3 of `read_virtual_uart` for a port that lv1 does not hold:
/// `LV1_NO_ENTRY` (-6), with r3 marked in the high word
/// [OFW-4.93 lv1 a:0x2F4604-0x2F4610].
///
/// The handler returns this r3 in these cases:
/// - r3 is above [`VIRTUAL_UART_PORT_MAX`];
/// - the table holds no endpoint for r3;
/// - the read function returns 7, because the byte at +128 of the
///   endpoint is not 0 [OFW-4.93 lv1 a:0x2F45D8-0x2F45DC].
pub const READ_VIRTUAL_UART_NO_PORT_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `read_virtual_uart` for a buffer address that no memory
/// region holds: `LV1_NO_ENTRY` (-6), with r4 marked in the high word
/// [OFW-4.93 lv1 a:0x2F4618-0x2F4624].
///
/// The handler returns this r3 in these cases:
/// - r4 is above [`VIRTUAL_UART_READ_ADDRESS_MAX`];
/// - no region holds r4;
/// - the region has no page array.
pub const READ_VIRTUAL_UART_NO_REGION_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 of `read_virtual_uart` for a region that fails one of these
/// checks: `LV1_TYPE_MISMATCH` (-8), with r4 marked in the high word
/// [OFW-4.93 lv1 a:0x2F462C-0x2F4638]:
/// - the region's class;
/// - the r5 bytes from r4 to the region's end.
pub const READ_VIRTUAL_UART_REGION_R3: u64 = 0x0000_0002_FFFF_FFF8;

/// The handler of hypercall 163 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualUartWriteHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `write_virtual_uart` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 163 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// The handler returns 0 in r5 to r10, and a call that fails also gets 0
/// in r4. A call with r5 = 0 returns r3 = 0 and r4 = 0. A call that passes
/// the checks writes all r5 bytes when the peer's receive buffer has r5
/// free bytes. The service that holds the peer reads them; see
/// [`GAME_OS_SERVICE_PORTS`](super::GAME_OS_SERVICE_PORTS).
///
/// A write-function failure other than 7 before the first byte returns
/// `LV1_WRONG_STATE` for 0x9FE5F901, and 0xFFFF8000 for other values
/// [OFW-4.93 lv1 a:0x2F2EA4-0x2F2EC4]; see
/// [`WRITE_VIRTUAL_UART_NO_PORT_R3`] for 7. A failure after one or more
/// bytes returns 0 with the sum in r4 [OFW-4.93 lv1 a:0x2F2E94-0x2F2E98].
///
/// Facts: `hcall:write_virtual_uart`, `topic:lv1.uart.write_function`.
pub const VIRTUAL_UART_WRITE_HANDLERS: &[VirtualUartWriteHandler] = &[VirtualUartWriteHandler {
    firmware: "4.93",
    handler: 0x2F2AF4,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn virtual_uart_write_handler(firmware: &str) -> Option<&'static VirtualUartWriteHandler> {
    VIRTUAL_UART_WRITE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The largest buffer address that `write_virtual_uart` looks up. The
/// handler refuses an r4 above 2^62 - 1, unsigned
/// [OFW-4.93 lv1 a:0x2F2B98-0x2F2BA4].
pub const VIRTUAL_UART_WRITE_ADDRESS_MAX: u64 = 0x3FFF_FFFF_FFFF_FFFF;

/// The r3 of `write_virtual_uart` for a port that lv1 does not hold:
/// `LV1_NO_ENTRY` (-6), with r3 marked in the high word
/// [OFW-4.93 lv1 a:0x2F2EC8-0x2F2ED4].
///
/// The handler returns this r3 in these cases:
/// - r3 is above [`VIRTUAL_UART_PORT_MAX`];
/// - the table holds no endpoint for r3;
/// - the write function returns 7 before it writes a byte
///   [OFW-4.93 lv1 a:0x2F2E9C-0x2F2EA0].
pub const WRITE_VIRTUAL_UART_NO_PORT_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `write_virtual_uart` for a buffer address that no memory
/// region holds: `LV1_NO_ENTRY` (-6), with r4 marked in the high word
/// [OFW-4.93 lv1 a:0x2F2EF0-0x2F2EFC].
///
/// The handler returns this r3 in these cases:
/// - r4 is above [`VIRTUAL_UART_WRITE_ADDRESS_MAX`];
/// - no region holds r4 [OFW-4.93 lv1 a:0x2F2C94-0x2F2C98];
/// - the region has no page array [OFW-4.93 lv1 a:0x2F2CC8-0x2F2CCC].
pub const WRITE_VIRTUAL_UART_NO_REGION_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 of `write_virtual_uart` for a region that fails one of these
/// checks: `LV1_TYPE_MISMATCH` (-8), with r4 marked in the high word
/// [OFW-4.93 lv1 a:0x2F2F10-0x2F2F1C]:
/// - the region's class;
/// - the r5 bytes from r4 to the region's end.
pub const WRITE_VIRTUAL_UART_REGION_R3: u64 = 0x0000_0002_FFFF_FFF8;

/// The r3 of `write_virtual_uart` for a port with no peer that has a
/// reference: `LV1_WRONG_STATE` (-11), with r3 marked in the high word
/// [OFW-4.93 lv1 a:0x2F2EDC-0x2F2EE8].
pub const WRITE_VIRTUAL_UART_NO_PEER_R3: u64 = 0x0000_0001_FFFF_FFF5;

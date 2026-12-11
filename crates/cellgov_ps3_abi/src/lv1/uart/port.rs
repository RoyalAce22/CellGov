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
/// # Return slots
///
/// The handler of `configure_virtual_uart_irq` (hypercall 166)
/// [OFW-4.93 lv1 a:0x2F2810] reads r3 and no other register
/// [OFW-4.93 lv1 a:0x2F2824]. r3 is the logical partition address of a
/// 32-byte bitmap. The handler returns the r3 that it builds in r31
/// [OFW-4.93 lv1 a:0x2F2A48]. Only a call that succeeds writes the return
/// slot of r4; see `lv1::event_port` for that slot. The vector's entry
/// zeroes the slots [OFW-4.93 lv1 a:0x0C08]. So r5 to r10 return 0, and r4
/// returns 0 for a call that fails.
///
/// # The checks of configure_virtual_uart_irq
///
/// The handler checks r3 in this order, and the first failure is the
/// answer:
///
/// 1. r3 is not above `VIRTUAL_UART_IRQ_ADDRESS_MAX`.
/// 2. A memory region holds r3. The handler looks up the region with the
///    function [OFW-4.93 lv1 a:0x2CE74C] [OFW-4.93 lv1 a:0x2F28BC-0x2F28F8],
///    as `configure_irq_state_bitmap` does; see `lv1::interrupt`.
/// 3. The region's class at +72 is the class in the TOC slot at r2 - 5872
///    [OFW-4.93 lv1 a:0x2F28FC-0x2F2910]. That slot and the slot that
///    `configure_irq_state_bitmap` checks, r2 - 7048, hold the same class
///    [OFW-4.93 lv1 a:0x358948] [OFW-4.93 lv1 a:0x3584B0].
/// 4. The region holds `VIRTUAL_UART_IRQ_BITMAP_BYTES` bytes from r3.
/// 5. The bitmap and its next byte are in one page of the region.
/// 6. The region has a page array at +176 [OFW-4.93 lv1 a:0x2F2948-0x2F2950].
///
/// `CONFIGURE_VIRTUAL_UART_IRQ_NO_REGION_R3` and the constants after it
/// give the r3 of each check.
///
/// # The configure step
///
/// The handler translates r3 to a real address through the region's page
/// array [OFW-4.93 lv1 a:0x2F2954-0x2F2984]. It then gives the function
/// [OFW-4.93 lv1 a:0x2F13FC] the partition's virtual UART interrupt
/// object, at +0x120 of the partition, and the real address
/// [OFW-4.93 lv1 a:0x2F2958-0x2F298C]. That function does these steps in
/// this order:
///
/// 1. It returns 5 when the object holds an outlet at +16
///    [OFW-4.93 lv1 a:0x2F1474-0x2F1480]. The handler maps 5 to
///    `CONFIGURE_VIRTUAL_UART_IRQ_CONFIGURED_R3`.
/// 2. It allocates a 152-byte object and constructs it with the function
///    [OFW-4.93 lv1 a:0x2DF6B8] [OFW-4.93 lv1 a:0x2F1484-0x2F14B0]. That
///    function has the instructions and the TOC slots of the event receive
///    port constructor [OFW-4.93 lv1 a:0x2DF60C-0x2DF6B4]
///    [OFW-4.93 lv1 a:0x2DF6B8-0x2DF760]. So the outlet takes the first
///    free id of the partition's object table, and has the port class and
///    no connection; see `lv1::event_port`.
/// 3. It checks that the region is live and is the caller's
///    [OFW-4.93 lv1 a:0x2F1528-0x2F1568] [OFW-4.93 lv1 a:0x2F1790-0x2F17DC].
/// 4. It keeps the real address at +48, the region at +24 and the outlet
///    at +16 of the object
///    [OFW-4.93 lv1 a:0x2F15C4-0x2F15CC] [OFW-4.93 lv1 a:0x2F15E8-0x2F15EC].
/// 5. It copies the object's 32-byte shadow at +56 to the bitmap
///    [OFW-4.93 lv1 a:0x2F15FC-0x2F1620].
/// 6. It puts the outlet in the slot of the object table that the
///    outlet's id at +72 names [OFW-4.93 lv1 a:0x2F1624-0x2F16F0].
/// 7. It gives the outlet to the event function [OFW-4.93 lv1 a:0x2DF808]
///    when the count of set shadow bits at +2200 is above 0
///    [OFW-4.93 lv1 a:0x2F16F4-0x2F1708].
///
/// The handler then stores the outlet's id in the return slot of r4, and
/// returns 0 [OFW-4.93 lv1 a:0x2F2A6C-0x2F2A8C].
///
/// Past the checks, these answers depend on lv1's own state:
///
/// - The live check of step 3 returns `CONFIGURE_VIRTUAL_UART_IRQ_NO_REGION_R3`
///   [OFW-4.93 lv1 a:0x2F17C8-0x2F17D8] [OFW-4.93 lv1 a:0x2F29BC-0x2F29D4].
/// - A failed allocation returns `LV1_RESOURCE_SHORTAGE` (-2),
///   zero-extended [OFW-4.93 lv1 a:0x2F1494-0x2F14A0]
///   [OFW-4.93 lv1 a:0x2F2AA0-0x2F2AB4].
///
/// The outlet passes each check of `connect_irq_plug_ext`, as an irq
/// outlet of a logical SPE does; see `lv1::spe`. The constructor
/// stores the word in the TOC slot at r2 - 6032 at +136 of the outlet
/// [OFW-4.93 lv1 a:0x2F14AC] [OFW-4.93 lv1 a:0x2DF710]. That word
/// [OFW-4.93 lv1 a:0x3588A8] is not the word of a port
/// [OFW-4.93 lv1 a:0x358160]. So `set_spe_transition_notifier` refuses the
/// outlet, as it refuses an outlet of a logical SPE.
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
/// The handler takes the region's page size from the exponent at +160
/// [OFW-4.93 lv1 a:0x2F290C]. It refuses a bitmap whose first byte and
/// the byte after its end are in two pages
/// [OFW-4.93 lv1 a:0x2F2928-0x2F2944]. It tests the offset of r3 from the
/// region's base [OFW-4.93 lv1 a:0x2F2914]. Each PPE page size is
/// a multiple of 4 KB [CBE-Handbook p:88 s:4.2.6.6]. So for a region whose
/// base is 4 KB-aligned, such as the real mode region at 0, a bitmap that
/// passes this test passes lv1's test for each page size.
pub const fn virtual_uart_irq_bitmap_in_small_page(address: u64) -> bool {
    let page = !((1u64 << SMALL_PAGE_LOG2) - 1);
    address & page == address.wrapping_add(VIRTUAL_UART_IRQ_BITMAP_BYTES) & page
}

/// The doubleword of the virtual UART's shadow, and the bit in it, that
/// hold the interrupt of port `port`.
///
/// lv1's status function reads the port at +168 of the endpoint. It
/// takes doubleword port / 64 and bit 63 - port % 64, with bit 0 the
/// least significant [OFW-4.93 lv1 a:0x2F2214-0x2F2248]. So port 0 is the
/// most significant bit of the first doubleword.
///
/// # The shadow
///
/// The object's init function [OFW-4.93 lv1 a:0x2F1258] sets these
/// fields:
///
/// - +16, the outlet, is 0 [OFW-4.93 lv1 a:0x2F12AC].
/// - +48 holds the address of the object's own doublewords at +88
///   [OFW-4.93 lv1 a:0x2F1270] [OFW-4.93 lv1 a:0x2F12BC].
/// - +56 to +87, the shadow, are 0 [OFW-4.93 lv1 a:0x2F130C-0x2F1318].
/// - +2200, the count of set shadow bits, is 0 [OFW-4.93 lv1 a:0x2F1308].
///
/// The raise step sets a shadow bit, adds 1 to the count, and stores the
/// shadow doubleword at the address that +48 holds
/// [OFW-4.93 lv1 a:0x2F225C-0x2F2278]. It does this only when the
/// endpoint's interrupt mask at +152 holds a bit of the event
/// [OFW-4.93 lv1 a:0x2F221C-0x2F2238]. The endpoint constructor sets the
/// mask to 0 [OFW-4.93 lv1 a:0x2F18DC]. The mask setter
/// [OFW-4.93 lv1 a:0x2F3F40-0x2F3F8C] is a step of the worker
/// [OFW-4.93 lv1 a:0x2F3C0C] of `set_virtual_uart_param` (hypercall 164),
/// which its handler calls [OFW-4.93 lv1 a:0x2F419C]. So the shadow and
/// the count stay 0 until the partition sets an endpoint's mask to a
/// value other than 0; see [`virtual_uart_status`].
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
/// # The kernel's outlet
///
/// The 4.93 kernel makes its `configure_virtual_uart_irq` call in the
/// function [OFW-4.93 lv2_kernel a:0x8000000000017ad0], and calls that
/// function again until it returns 0
/// [OFW-4.93 lv2_kernel a:0x8000000000017cac-0x8000000000017cb8]. The
/// partition's other objects decide the outlet id, so the console capture
/// in `GAME_OS_VIRTUAL_UART_IRQ_CALLS` gives it.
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
/// # The parameters of a port
///
/// The handler of `get_virtual_uart_param` (hypercall 165)
/// [OFW-4.93 lv1 a:0x2F3A68] keeps r3 and r4
/// [OFW-4.93 lv1 a:0x2F3A78] [OFW-4.93 lv1 a:0x2F3A90]. It zeroes a stack
/// slot, and gives r3, r4 and the slot to the worker
/// [OFW-4.93 lv1 a:0x2F3AF0-0x2F3B04]. It then stores the slot in the
/// return slot of r4 [OFW-4.93 lv1 a:0x2F3B08-0x2F3B18], and returns the
/// worker's r3 [OFW-4.93 lv1 a:0x2F3B7C]. The worker writes the slot
/// only when it returns 0, and the vector's entry zeroes the return slots
/// [OFW-4.93 lv1 a:0x0C08]. So r4 returns 0 for a call that fails, and r5
/// to r10 return 0.
///
/// The worker [OFW-4.93 lv1 a:0x2F34E0] does these steps in this order:
///
/// 1. It refuses r3 above `VIRTUAL_UART_PORT_MAX`
///    [OFW-4.93 lv1 a:0x2F34E0] [OFW-4.93 lv1 a:0x2F34F8].
/// 2. It reads the port's endpoint from the slot of r3 in the table at
///    +152 of the virtual UART object, at +0x120 of the partition
///    [OFW-4.93 lv1 a:0x2F34FC-0x2F3580]. It refuses a slot with no
///    endpoint [OFW-4.93 lv1 a:0x2F3584-0x2F35C0].
/// 3. It refuses r4 above `VIRTUAL_UART_PARAM_MAX`
///    [OFW-4.93 lv1 a:0x2F35C4-0x2F35D8].
/// 4. It reads the parameter through a table of eight entries
///    [OFW-4.93 lv1 a:0x2F35F0-0x2F3628], stores it in the slot, and
///    returns 0. The entry for 7 computes the port's interrupt status;
///    see `VIRTUAL_UART_PARAM_INTERRUPT_STATUS`.
///
/// The endpoint's init function stores its buffer size at +112
/// [OFW-4.93 lv1 a:0x2EF650] [OFW-4.93 lv1 a:0x2EF68C].
/// `set_virtual_uart_param` sets only the parameters 0 to 2 and refuses
/// the others [OFW-4.93 lv1 a:0x2F3CFC-0x2F3D08]
/// [OFW-4.93 lv1 a:0x2F3DF0-0x2F3E04]. So no hypercall changes a buffer
/// size. lv1 makes the endpoints when it makes the partition, so no image
/// read gives their sizes; see `GAME_OS_VIRTUAL_UART_PORTS`.
///
/// lv1's own code can change the two sizes while the partition runs:
///
/// - The endpoint holds its peer in a weak reference at +56, whose target
///   is at +72 [OFW-4.93 lv1 a:0x2EF734-0x2EF744]. A function links two
///   endpoints as peers [OFW-4.93 lv1 a:0x2EFE6C-0x2EFEC0], and another
///   unlinks them [OFW-4.93 lv1 a:0x2EFB50-0x2EFB60]. lv1's service code
///   calls the link function [OFW-4.93 lv1 a:0x29A218]
///   [OFW-4.93 lv1 a:0x2AA320] [OFW-4.93 lv1 a:0x2AA420]
///   [OFW-4.93 lv1 a:0x2F5904].
/// - The word at +8 is the reference count, in steps of 4
///   [OFW-4.93 lv1 a:0x2BED58-0x2BED6C] [OFW-4.93 lv1 a:0x2BEE78-0x2BEE8C].
///   So parameter 5 gives 0 once the peer has no reference.
/// - The port function puts a new endpoint in the port's slot and
///   releases the old one [OFW-4.93 lv1 a:0x2F1A0C-0x2F1A1C]. lv1's service
///   code calls it [OFW-4.93 lv1 a:0x29A390] [OFW-4.93 lv1 a:0x2A99FC].
///
/// No image read shows when that code runs. So the capture gives the sizes
/// only at the kernel's own calls; see `GAME_OS_VIRTUAL_UART_PARAM_CALLS`.
///
/// The 4.93 kernel's open function reads both sizes with hypercall 165
/// [OFW-4.93 lv2_kernel a:0x8000000000017708-0x8000000000017750]. It stores
/// them in its port record only after r3 = 0
/// [OFW-4.93 lv2_kernel a:0x8000000000017740]
/// [OFW-4.93 lv2_kernel a:0x800000000001775c]. The capture
/// `VIRTUAL_UART_PORT_CAPTURE` reads them from those records.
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
/// So the value changes when lv1 links the port to another peer.
pub const VIRTUAL_UART_PARAM_TX_BUFFER_SIZE: u64 = 5;

/// The parameter id of the port's interrupt status,
/// `PARAM_INTERRUPT_STATUS` in Linux `drivers/ps3/ps3-vuart.c`.
///
/// The worker's entry for 7 locks the endpoint at +80. It then gives the
/// endpoint to the function [OFW-4.93 lv1 a:0x2F0CC4], and stores that
/// function's r3 as the value [OFW-4.93 lv1 a:0x2F3900-0x2F3954]
/// [OFW-4.93 lv1 a:0x2F367C-0x2F36A0]. That function computes the bits of
/// [`virtual_uart_status`] from the endpoint and its peer
/// [OFW-4.93 lv1 a:0x2F0D00-0x2F0D7C]. It gives 0 when the byte at +128 of
/// the endpoint is not 0 [OFW-4.93 lv1 a:0x2F0CC8-0x2F0CD4]. So the value
/// changes with the port's traffic and its triggers.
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
/// calls, and to no other call. The 4.93 kernel's open function sends 165
/// with r4 = 3 [OFW-4.93 lv2_kernel a:0x8000000000017714-0x8000000000017730],
/// then with r4 = 5
/// [OFW-4.93 lv2_kernel a:0x8000000000017744-0x8000000000017750].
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
/// # Setting a parameter of a port
///
/// The handler of `set_virtual_uart_param` (hypercall 164)
/// [OFW-4.93 lv1 a:0x2F4100] gives r3, r4
/// and r5 to the worker [OFW-4.93 lv1 a:0x2F4190-0x2F419C]. It returns
/// the worker's r3 [OFW-4.93 lv1 a:0x2F41A4] [OFW-4.93 lv1 a:0x2F4208],
/// and writes no return slot. The vector's entry zeroes the return slots
/// [OFW-4.93 lv1 a:0x0C08], so r4 to r10 return 0.
///
/// The worker [OFW-4.93 lv1 a:0x2F3C0C] does these steps in this order:
///
/// 1. It refuses r3 above `VIRTUAL_UART_PORT_MAX`
///    [OFW-4.93 lv1 a:0x2F3C0C] [OFW-4.93 lv1 a:0x2F3C30].
/// 2. It reads the port's endpoint from the slot of r3 in the table at
///    +152 of the virtual UART object [OFW-4.93 lv1 a:0x2F3C34-0x2F3CB8].
///    It refuses a slot with no endpoint [OFW-4.93 lv1 a:0x2F3CF4-0x2F3CF8].
/// 3. It refuses r4 above `VIRTUAL_UART_SET_PARAM_MAX`
///    [OFW-4.93 lv1 a:0x2F3CFC-0x2F3D08] [OFW-4.93 lv1 a:0x2F3DF0-0x2F3E04].
/// 4. For the mask, it refuses r5 above `VIRTUAL_UART_INTERRUPT_MASK_MAX`.
/// 5. It stores r5 in the endpoint's field of r4; see
///    `VIRTUAL_UART_PARAM_TX_TRIGGER` for the fields.
/// 6. It calls each listener in the list at +48 of the endpoint
///    [OFW-4.93 lv1 a:0x2F3D70-0x2F3DC4], and returns 0
///    [OFW-4.93 lv1 a:0x2F3DC8-0x2F3DCC].
///
/// The endpoint constructor sets the three fields to 0
/// [OFW-4.93 lv1 a:0x2F1864] [OFW-4.93 lv1 a:0x2F18D4-0x2F18DC]. The
/// image read has no other store to the three fields of an endpoint.
/// `get_virtual_uart_param` reads them for the parameters 0 to 2
/// [OFW-4.93 lv1 a:0x2F3670] [OFW-4.93 lv1 a:0x2F36F4]
/// [OFW-4.93 lv1 a:0x2F3748]. The port function can put a new endpoint in
/// the port's slot, as [`VIRTUAL_UART_PARAM_HANDLERS`] gives. So
/// the three values of a port can return to 0 at a time that no image
/// read shows.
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
/// # The interrupt status
///
/// The port function adds a listener to the endpoint that it puts in a
/// port's slot [OFW-4.93 lv1 a:0x2F1A50-0x2F1A70]. The listener holds the
/// virtual UART object and the status function
/// [OFW-4.93 lv1 a:0x2F0F18-0x2F0F94] [OFW-4.93 lv1 a:0x3588C0]
/// [OFW-4.93 lv1 a:0x349908]. The method that the worker calls
/// [OFW-4.93 lv1 a:0x3625F0-0x362604] [OFW-4.93 lv1 a:0x3495A8] calls the
/// status function with the object and the endpoint
/// [OFW-4.93 lv1 a:0x2F0AF4-0x2F0B38].
///
/// The list at +48 of an endpoint holds only this listener:
///
/// - The port function's call is the only call of the listener's builder
///   in the image read, and no word of the image holds the builder's
///   descriptor [OFW-4.93 lv1 a:0x349728].
/// - The builder claims the slot at +160 of the endpoint. When the slot
///   holds a listener, it removes the new listener from the list again
///   [OFW-4.93 lv1 a:0x2F0FBC-0x2F1058].
/// - The other builders of the same form add their listener to an object
///   that they make. That object is no endpoint
///   [OFW-4.93 lv1 a:0x209E5C-0x209ED4] [OFW-4.93 lv1 a:0x22E0B4-0x22E12C]
///   [OFW-4.93 lv1 a:0x2F55D8-0x2F5668].
///
/// The status function [OFW-4.93 lv1 a:0x2F20E4] acts only when the
/// port's slot holds the endpoint [OFW-4.93 lv1 a:0x2F2128-0x2F2140]. It
/// sets these bits of the status:
///
/// - 1 when the endpoint has a peer with a reference, and the doubleword
///   at +120 of the peer is not above the transmit trigger
///   [OFW-4.93 lv1 a:0x2F21E0-0x2F2204] [OFW-4.93 lv1 a:0x2F2380-0x2F2384];
/// - 2 when the buffer size less the doubleword at +120 of the endpoint
///   is not above the receive trigger
///   [OFW-4.93 lv1 a:0x2F2208-0x2F2210] [OFW-4.93 lv1 a:0x2F233C-0x2F2348];
/// - 4 when the endpoint has no peer with a reference
///   [OFW-4.93 lv1 a:0x2F21B0-0x2F21C8] [OFW-4.93 lv1 a:0x2F21E8]
///   [OFW-4.93 lv1 a:0x2F23A4];
/// - 8 when the endpoint has a peer with a reference
///   [OFW-4.93 lv1 a:0x2F21F4-0x2F21FC]. No mask that lv1 accepts holds
///   this bit.
///
/// The function computes the status after each call of
/// `set_virtual_uart_param` that succeeds, the mask call included
/// [OFW-4.93 lv1 a:0x2F3FB0-0x2F4008]. It then does one of these steps:
///
/// - When the byte at +128 of the endpoint is 0, and the status and the
///   mask share a bit [OFW-4.93 lv1 a:0x2F221C-0x2F224C], it sets the
///   port's shadow bit, as [`virtual_uart_shadow_bit`] gives
///   [OFW-4.93 lv1 a:0x2F217C-0x2F2184] [OFW-4.93 lv1 a:0x2F221C-0x2F2278].
///   It gives the outlet to the event function when the count becomes 1
///   [OFW-4.93 lv1 a:0x2F227C-0x2F2280] [OFW-4.93 lv1 a:0x2F2394-0x2F239C].
/// - Otherwise, when the port's shadow bit is set, it clears the bit
///   [OFW-4.93 lv1 a:0x2F22DC-0x2F2334].
///
/// So a call that leaves the mask at 0 sets no shadow bit, and changes no
/// byte while the shadow is 0. A call that leaves a mask other than 0 can
/// raise the port's interrupt. Whether it does depends on the peer and on
/// the doublewords at +120, which change with the port's traffic;
/// `virtual_uart_status` computes the status from them. The kernel sets
/// such a mask on each of its ports; see `VIRTUAL_UART_PORT_MASK_CAPTURE`.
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
/// # Reading a port
///
/// The handler of `read_virtual_uart` (hypercall 162)
/// [OFW-4.93 lv1 a:0x2F429C] keeps r3, r4
/// and r5 [OFW-4.93 lv1 a:0x2F42B0] [OFW-4.93 lv1 a:0x2F42D8-0x2F42DC].
/// It does these steps in this order:
///
/// 1. It refuses r3 above `VIRTUAL_UART_PORT_MAX`
///    [OFW-4.93 lv1 a:0x2F433C-0x2F4340].
/// 2. It refuses r4 above `VIRTUAL_UART_READ_ADDRESS_MAX`.
/// 3. It reads the port's endpoint from the slot of r3 in the table at
///    +152 of the virtual UART object [OFW-4.93 lv1 a:0x2F4354-0x2F43D4].
///    It refuses a slot with no endpoint [OFW-4.93 lv1 a:0x2F4410-0x2F4414].
/// 4. It looks up the memory region of r4 with the function
///    [OFW-4.93 lv1 a:0x2CE74C] [OFW-4.93 lv1 a:0x2F4418-0x2F4444]. It
///    checks the region's class against the TOC slot at r2 - 5872, as
///    `configure_virtual_uart_irq` does [OFW-4.93 lv1 a:0x2F4448-0x2F4458].
/// 5. It refuses a region with fewer than r5 bytes from r4 to its end
///    [OFW-4.93 lv1 a:0x2F445C-0x2F446C], and a region with no page array
///    at +176 [OFW-4.93 lv1 a:0x2F4470-0x2F4478].
/// 6. For each page of the buffer, it gives the endpoint, the page's real
///    address and the bytes left in the page to the read function
///    [OFW-4.93 lv1 a:0x2F447C-0x2F44F4]. It stops after a read of 0
///    bytes, or when no byte is left [OFW-4.93 lv1 a:0x2F4500-0x2F4528].
/// 7. It stores the sum of the bytes in the return slot of r4, and returns
///    0 [OFW-4.93 lv1 a:0x2F452C-0x2F4538] [OFW-4.93 lv1 a:0x2F45A0].
///
/// A refusal skips that store [OFW-4.93 lv1 a:0x2F4604-0x2F4614], and the
/// vector's entry zeroes the return slots [OFW-4.93 lv1 a:0x0C08]. So r4
/// returns 0 for a call that fails, and r5 to r10 return 0. See
/// `READ_VIRTUAL_UART_NO_PORT_R3` for the r3 of each check.
///
/// The read function [OFW-4.93 lv1 a:0x2F06C0] reads the endpoint's
/// receive buffer:
///
/// - It returns 7 when the byte at +128 of the endpoint is not 0
///   [OFW-4.93 lv1 a:0x2F0740-0x2F074C].
/// - It copies the lesser of the bytes asked for and the doubleword at
///   +120, the count of bytes that the buffer holds
///   [OFW-4.93 lv1 a:0x2F0750-0x2F0770]. It copies from the read pointer
///   at +96, which wraps in the buffer at +104 of the size at +112
///   [OFW-4.93 lv1 a:0x2F06D8-0x2F0710] [OFW-4.93 lv1 a:0x2F0780-0x2F07F0].
/// - After it copies one or more bytes, it stores the new read pointer and
///   count [OFW-4.93 lv1 a:0x2F07FC-0x2F0810]. It then calls the listeners
///   of the endpoint and of its peer [OFW-4.93 lv1 a:0x2F0830-0x2F0940],
///   which compute the interrupt status that [`virtual_uart_status`] gives.
/// - When the buffer holds no byte and the endpoint has a peer with a
///   reference, it returns 0 with 0 bytes read, and changes nothing
///   [OFW-4.93 lv1 a:0x2F09F8-0x2F0A64] [OFW-4.93 lv1 a:0x2F0944-0x2F0948].
/// - When the buffer holds no byte and the endpoint has no such peer, the
///   handler returns `LV1_WRONG_STATE` (-11), with r3 marked
///   [OFW-4.93 lv1 a:0x2F0A68-0x2F0A70] [OFW-4.93 lv1 a:0x2F45E0-0x2F45F0]
///   [OFW-4.93 lv1 a:0x2F464C-0x2F4658].
///
/// So the answer to a call that passes the checks depends on the bytes in
/// the port's receive buffer. lv1's endpoint write function
/// [OFW-4.93 lv1 a:0x2F0494] puts bytes in that buffer. These callers
/// reach it:
///
/// - `write_virtual_uart` (hypercall 163), for the bytes that the
///   partition sends to the port's peer [OFW-4.93 lv1 a:0x2F2D90];
/// - four functions of lv1's own code
///   [OFW-4.93 lv1 a:0x2F31B4] [OFW-4.93 lv1 a:0x2F53F0]
///   [OFW-4.93 lv1 a:0x2F59DC] [OFW-4.93 lv1 a:0x2F775C].
///
/// One of these functions [OFW-4.93 lv1 a:0x2F30A0] serves a write whose
/// buffer lv1 translates through the function [OFW-4.93 lv1 a:0x29D074]
/// [OFW-4.93 lv1 a:0x2A9DB8] [OFW-4.93 lv1 a:0x2A9E20]. For most ports, no
/// image read shows when lv1's services make these writes, or which bytes
/// they write. The two service ports are the exception; see
/// [`GAME_OS_SERVICE_PORTS`](super::GAME_OS_SERVICE_PORTS).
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
/// # Writing a port
///
/// The handler of `write_virtual_uart` (hypercall 163)
/// [OFW-4.93 lv1 a:0x2F2AF4] keeps r3, r4
/// and r5 [OFW-4.93 lv1 a:0x2F2B08] [OFW-4.93 lv1 a:0x2F2B2C-0x2F2B30].
/// It does these steps in this order:
///
/// 1. It refuses r3 above `VIRTUAL_UART_PORT_MAX`
///    [OFW-4.93 lv1 a:0x2F2B90-0x2F2B94].
/// 2. It refuses r4 above `VIRTUAL_UART_WRITE_ADDRESS_MAX`.
/// 3. It reads the port's endpoint from the slot of r3 in the table at
///    +152 of the virtual UART object. It refuses a slot with no endpoint
///    [OFW-4.93 lv1 a:0x2F2BA8-0x2F2C68].
/// 4. It looks up the memory region of r4 with the function
///    [OFW-4.93 lv1 a:0x2CE74C] [OFW-4.93 lv1 a:0x2F2C6C-0x2F2C98]. It
///    makes the checks of `read_virtual_uart` on the region: the class
///    [OFW-4.93 lv1 a:0x2F2C9C-0x2F2CAC], the r5 bytes from r4 to the end
///    [OFW-4.93 lv1 a:0x2F2CB0-0x2F2CC0], and the page array at +176
///    [OFW-4.93 lv1 a:0x2F2CC4-0x2F2CCC].
/// 5. It refuses an endpoint with no peer that has a reference
///    [OFW-4.93 lv1 a:0x2F2CF8-0x2F2D3C] [OFW-4.93 lv1 a:0x2F2F24-0x2F2F28].
/// 6. For each page of the buffer, it gives the endpoint, the page's real
///    address and the bytes left in the page to the write function
///    [OFW-4.93 lv1 a:0x2F2D40-0x2F2D90]. It stops after a write of 0
///    bytes, or when no byte is left [OFW-4.93 lv1 a:0x2F2D9C-0x2F2DF0].
/// 7. It stores the sum of the bytes in the return slot of r4, and returns
///    0 [OFW-4.93 lv1 a:0x2F2DF4-0x2F2E00] [OFW-4.93 lv1 a:0x2F2E68].
///
/// The return slot is the slot that `read_virtual_uart` writes
/// [OFW-4.93 lv1 a:0x2F452C-0x2F4538]. A refusal skips the store, and the
/// vector's entry zeroes the return slots [OFW-4.93 lv1 a:0x0C08]. So r4
/// returns 0 for a call that fails, and r5 to r10 return 0. A call with
/// r5 = 0 gives no byte to the write function, and returns r3 = 0 and
/// r4 = 0. See `WRITE_VIRTUAL_UART_NO_PORT_R3` for the r3 of each check.
///
/// Another failure of the write function before it writes a byte returns
/// `LV1_WRONG_STATE` for 0x9FE5F901, or 0xFFFF8000 for other values
/// [OFW-4.93 lv1 a:0x2F2EA4-0x2F2EC4]. A failure after it writes one or
/// more bytes returns 0 with the sum in r4
/// [OFW-4.93 lv1 a:0x2F2E94-0x2F2E98].
///
/// The write function [OFW-4.93 lv1 a:0x2F0494] writes to the receive
/// buffer of the endpoint's peer:
///
/// - When the endpoint has a peer with a reference, it gives the peer to
///   the function [OFW-4.93 lv1 a:0x2F00F4]
///   [OFW-4.93 lv1 a:0x2F04E4-0x2F0530].
/// - That function copies the lesser of the bytes asked for and the free
///   bytes of the peer's buffer: the size at +112 less the count at +120
///   [OFW-4.93 lv1 a:0x2F0290-0x2F02BC]. It copies to the write pointer at
///   +88, which wraps in the buffer at +104
///   [OFW-4.93 lv1 a:0x2F02C0-0x2F0318].
/// - After it copies one or more bytes, it stores the new write pointer
///   and count [OFW-4.93 lv1 a:0x2F0324-0x2F0334]. It then calls the
///   listeners of the peer [OFW-4.93 lv1 a:0x2F0358-0x2F03AC]. The write
///   function then calls the listeners of the endpoint
///   [OFW-4.93 lv1 a:0x2F0548-0x2F059C], which compute the interrupt
///   status that [`virtual_uart_status`] gives.
/// - When the endpoint has no such peer, or that function fails
///   [OFW-4.93 lv1 a:0x2F0534-0x2F0538], it returns 7 when the byte at
///   +128 of the endpoint is not 0, and 0x9FE5F901 when that byte is 0
///   [OFW-4.93 lv1 a:0x2F062C-0x2F0644].
///
/// So a call that passes the checks writes all r5 bytes when the peer's
/// receive buffer has r5 free bytes. The service that holds the peer
/// reads them; see [`GAME_OS_SERVICE_PORTS`](super::GAME_OS_SERVICE_PORTS).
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

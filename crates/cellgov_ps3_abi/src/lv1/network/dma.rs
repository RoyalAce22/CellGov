//! The receive DMA and the transmit DMA of the network device.
//!
//! Facts: `hcall:net_start_tx_dma`, `hcall:net_stop_tx_dma`, `hcall:net_start_rx_dma`,
//! `hcall:net_stop_rx_dma`, `topic:lv1.network.transmit_dma_start_function`,
//! `topic:lv1.network.transmit_dma_stop_function`,
//! `topic:lv1.network.receive_dma_start_function`,
//! `topic:lv1.network.receive_dma_stop_function`.

use crate::lv1::status::{zero_extended, LV1_BUSY, LV1_WRONG_STATE};

/// The handlers of hypercalls 187 to 190 in one firmware's lv1.
///
/// Each handler returns 0 in r4 to r10. A start call that passes every
/// check starts its DMA at the low word of r5, and checks no bit of r5.
/// A stop call reads no input after r4.
///
/// lv1 queues at most one start of the transmit DMA. While the transmit
/// DMA runs and the queue is empty, a `net_start_tx_dma` call gets 0, and
/// lv1 queues its r5. An r5 of 0 leaves the queue empty.
///
/// Facts: `hcall:net_start_tx_dma`, `hcall:net_stop_tx_dma`,
/// `hcall:net_start_rx_dma`, `hcall:net_stop_rx_dma`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetworkDmaHandlers {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `net_start_tx_dma` handler.
    pub start_tx: u32,
    /// The address of the `net_stop_tx_dma` handler.
    pub stop_tx: u32,
    /// The address of the `net_start_rx_dma` handler.
    pub start_rx: u32,
    /// The address of the `net_stop_rx_dma` handler.
    pub stop_rx: u32,
}

/// Each firmware whose lv1 image shows the handlers, ascending.
///
/// The addresses are the entries of hypercalls 187 to 190 in the live
/// 4.93 hypercall table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const NETWORK_DMA_HANDLERS: &[NetworkDmaHandlers] = &[NetworkDmaHandlers {
    firmware: "4.93",
    start_tx: 0x307498,
    stop_tx: 0x307030,
    start_rx: 0x3087CC,
    stop_rx: 0x3085C8,
}];

/// The handlers of the firmware version `firmware`, or `None` when no lv1
/// image read shows them.
pub fn network_dma_handlers(firmware: &str) -> Option<&'static NetworkDmaHandlers> {
    NETWORK_DMA_HANDLERS
        .iter()
        .find(|handlers| handlers.firmware == firmware)
}

/// The largest bus id that the first check of each handler passes,
/// unsigned [OFW-4.93 lv1 a:0x307530-0x307534]
/// [OFW-4.93 lv1 a:0x3070B8-0x3070BC] [OFW-4.93 lv1 a:0x308864-0x308868]
/// [OFW-4.93 lv1 a:0x308650-0x308654].
pub const NETWORK_DMA_BUS_MAX: u64 = 4;

/// The bus id of the network device [OFW-4.93 lv1 a:0x307538-0x30753C]
/// [OFW-4.93 lv1 a:0x3070C0-0x3070C4] [OFW-4.93 lv1 a:0x30886C-0x308870]
/// [OFW-4.93 lv1 a:0x308658-0x30865C].
pub const NETWORK_DMA_BUS: u64 = 1;

/// The device id of the network device on [`NETWORK_DMA_BUS`]
/// [OFW-4.93 lv1 a:0x307540-0x307544] [OFW-4.93 lv1 a:0x3070C8-0x3070CC]
/// [OFW-4.93 lv1 a:0x308874-0x308878] [OFW-4.93 lv1 a:0x308660-0x308664].
pub const NETWORK_DMA_DEVICE: u64 = 0;

/// The r3 for a bus id above [`NETWORK_DMA_BUS_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3 marked
/// [OFW-4.93 lv1 a:0x3076AC-0x3076B8] [OFW-4.93 lv1 a:0x307208-0x307214]
/// [OFW-4.93 lv1 a:0x3089D8-0x3089E4] [OFW-4.93 lv1 a:0x30879C-0x3087A8].
pub const NETWORK_DMA_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 for a bus id other than [`NETWORK_DMA_BUS`] that passes the
/// range check: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x30767C-0x307688] [OFW-4.93 lv1 a:0x3071E0-0x3071EC]
/// [OFW-4.93 lv1 a:0x3089B0-0x3089BC] [OFW-4.93 lv1 a:0x308778-0x308784].
pub const NETWORK_DMA_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 for a device id other than [`NETWORK_DMA_DEVICE`] on
/// [`NETWORK_DMA_BUS`]: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x3075C8-0x3075D4] [OFW-4.93 lv1 a:0x307150-0x30715C]
/// [OFW-4.93 lv1 a:0x3088FC-0x308908] [OFW-4.93 lv1 a:0x3086E8-0x3086F4].
pub const NETWORK_DMA_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 for a network device whose state word is not 2:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x307594-0x30759C] [OFW-4.93 lv1 a:0x30711C-0x307124]
/// [OFW-4.93 lv1 a:0x3088C8-0x3088D0] [OFW-4.93 lv1 a:0x3086B4-0x3086BC].
pub const NETWORK_DMA_WRONG_STATE_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 of a start call for an r6 other than 0:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r6 marked
/// [OFW-4.93 lv1 a:0x307660-0x307674] [OFW-4.93 lv1 a:0x308994-0x3089A8].
pub const NETWORK_DMA_START_R6_R3: u64 = 0x0000_0008_FFFF_FFEF;

/// The r3 of a start call that lv1 can neither start nor queue: `LV1_BUSY`
/// (-9), zero-extended.
/// - `net_start_rx_dma` gives it while the receive DMA runs
///   [OFW-4.93 lv1 a:0x242A04-0x242A0C] [OFW-4.93 lv1 a:0x3089D0].
/// - `net_start_tx_dma` gives it while the transmit DMA runs and a start is
///   queued [OFW-4.93 lv1 a:0x24356C-0x24359C] [OFW-4.93 lv1 a:0x3076A4].
pub const NETWORK_DMA_START_BUSY_R3: u64 = zero_extended(LV1_BUSY);

/// The size and the alignment in bytes of a descriptor of the network
/// device.
///
/// Linux `drivers/net/ethernet/toshiba/ps3_gelic_net.h` gives eight words
/// in `struct gelic_hw_regs`, and aligns `struct gelic_descr` to 32 bytes.
///
/// Facts: `lv1.network.4_93_kernel_s_call_of_net_start_rx_dma.descriptor`.
pub const NETWORK_DESCRIPTOR_SIZE: u32 = 32;

/// The offset in bytes of a descriptor's status word.
///
/// Facts: `lv1.network.4_93_kernel_s_call_of_net_start_rx_dma.device_owned`,
/// `lv1.network.4_93_kernel_s_call_of_net_start_tx_dma.device_owned`.
pub const NETWORK_DESCRIPTOR_STATUS_OFFSET: u32 = 12;

/// Whether the descriptor status word `status` gives the descriptor to
/// the device: its high nibble is 10.
///
/// Facts: `lv1.network.4_93_kernel_s_call_of_net_start_rx_dma.device_owned`,
/// `lv1.network.4_93_kernel_s_call_of_net_start_tx_dma.device_owned`.
pub const fn descriptor_device_owned(status: u32) -> bool {
    status >> 28 == 10
}

/// The r3 of the bus and device checks of each handler for device
/// `device` of bus `bus`, or `None` when the network device passes them.
///
/// The checks run in this order:
/// 1. a bus id above [`NETWORK_DMA_BUS_MAX`] gets
///    [`NETWORK_DMA_BUS_RANGE_R3`];
/// 2. a bus id other than [`NETWORK_DMA_BUS`] gets
///    [`NETWORK_DMA_NO_BUS_R3`];
/// 3. a device id other than [`NETWORK_DMA_DEVICE`] gets
///    [`NETWORK_DMA_NO_DEVICE_R3`].
pub const fn network_dma_device_r3(bus: u64, device: u64) -> Option<u64> {
    if bus > NETWORK_DMA_BUS_MAX {
        Some(NETWORK_DMA_BUS_RANGE_R3)
    } else if bus != NETWORK_DMA_BUS {
        Some(NETWORK_DMA_NO_BUS_R3)
    } else if device != NETWORK_DMA_DEVICE {
        Some(NETWORK_DMA_NO_DEVICE_R3)
    } else {
        None
    }
}

//! The receive DMA of the network device.
//!
//! Facts: `hcall:net_start_rx_dma`,
//! `topic:lv1.network.receive_dma_start_function`.

use crate::lv1::status::{zero_extended, LV1_BUSY, LV1_WRONG_STATE};

/// The handler of hypercall 189 in one firmware's lv1.
///
/// The handler returns 0 in r4 to r10. A call that passes every check
/// starts the receive DMA at the low word of r5, and checks no bit of r5.
///
/// Facts: `hcall:net_start_rx_dma`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RxDmaStartHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `net_start_rx_dma` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 189 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const RX_DMA_START_HANDLERS: &[RxDmaStartHandler] = &[RxDmaStartHandler {
    firmware: "4.93",
    handler: 0x3087CC,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn rx_dma_start_handler(firmware: &str) -> Option<&'static RxDmaStartHandler> {
    RX_DMA_START_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The largest bus id that the handler's first check passes, unsigned
/// [OFW-4.93 lv1 a:0x308864-0x308868].
pub const RX_DMA_START_BUS_MAX: u64 = 4;

/// The bus id of the network device [OFW-4.93 lv1 a:0x30886C-0x308870].
pub const RX_DMA_START_BUS: u64 = 1;

/// The device id of the network device on [`RX_DMA_START_BUS`]
/// [OFW-4.93 lv1 a:0x308874-0x308878].
pub const RX_DMA_START_DEVICE: u64 = 0;

/// The r3 for a bus id above [`RX_DMA_START_BUS_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3 marked
/// [OFW-4.93 lv1 a:0x3089D8-0x3089E4].
pub const RX_DMA_START_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 for a bus id other than [`RX_DMA_START_BUS`] that passes the
/// range check: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x3089B0-0x3089BC].
pub const RX_DMA_START_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 for a device id other than [`RX_DMA_START_DEVICE`] on
/// [`RX_DMA_START_BUS`]: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x3088FC-0x308908].
pub const RX_DMA_START_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 for a network device whose state word is not 2:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x3088C8-0x3088D0].
pub const RX_DMA_START_WRONG_STATE_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 for an r6 other than 0: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// with r6 marked [OFW-4.93 lv1 a:0x308994-0x3089A8].
pub const RX_DMA_START_R6_R3: u64 = 0x0000_0008_FFFF_FFEF;

/// The r3 for a call while the receive DMA runs: `LV1_BUSY` (-9),
/// zero-extended [OFW-4.93 lv1 a:0x242A04-0x242A0C]
/// [OFW-4.93 lv1 a:0x3089D0].
pub const RX_DMA_START_BUSY_R3: u64 = zero_extended(LV1_BUSY);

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
/// Facts: `lv1.network.4_93_kernel_s_call_of_net_start_rx_dma.device_owned`.
pub const NETWORK_DESCRIPTOR_STATUS_OFFSET: u32 = 12;

/// Whether the descriptor status word `status` gives the descriptor to
/// the device: its high nibble is 10.
///
/// Facts: `lv1.network.4_93_kernel_s_call_of_net_start_rx_dma.device_owned`.
pub const fn descriptor_device_owned(status: u32) -> bool {
    status >> 28 == 10
}

/// The r3 of the handler's bus and device checks for device `device` of
/// bus `bus`, or `None` when the network device passes them.
///
/// The checks run in this order:
/// 1. a bus id above [`RX_DMA_START_BUS_MAX`] gets
///    [`RX_DMA_START_BUS_RANGE_R3`];
/// 2. a bus id other than [`RX_DMA_START_BUS`] gets
///    [`RX_DMA_START_NO_BUS_R3`];
/// 3. a device id other than [`RX_DMA_START_DEVICE`] gets
///    [`RX_DMA_START_NO_DEVICE_R3`].
pub const fn rx_dma_start_device_r3(bus: u64, device: u64) -> Option<u64> {
    if bus > RX_DMA_START_BUS_MAX {
        Some(RX_DMA_START_BUS_RANGE_R3)
    } else if bus != RX_DMA_START_BUS {
        Some(RX_DMA_START_NO_BUS_R3)
    } else if device != RX_DMA_START_DEVICE {
        Some(RX_DMA_START_NO_DEVICE_R3)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "../tests/network_rx_dma_tests.rs"]
mod tests;

use super::*;
use crate::lv1::r3_marks::high_word_marked;
use crate::lv1::status::{LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// - [OFW-4.93 lv1 a:0x3089D8-0x3089E4] builds -17 with mark 1.
/// - [OFW-4.93 lv1 a:0x3089B0-0x3089BC] builds -6 with mark 1.
/// - [OFW-4.93 lv1 a:0x3088FC-0x308908] builds -6 with mark 2.
/// - [OFW-4.93 lv1 a:0x30899C-0x3089A8] builds -17 with mark 8.
/// - [OFW-4.93 lv1 a:0x3088C8-0x3088D0] builds -11 with no mark.
/// - [OFW-4.93 lv1 a:0x242A08] gives -9, and
///   [OFW-4.93 lv1 a:0x3089D0] keeps its low word.
#[test]
fn each_rx_dma_start_status_is_its_lv1_status_with_the_mark_in_the_high_word() {
    assert_eq!(
        RX_DMA_START_BUS_RANGE_R3,
        high_word_marked(1, LV1_ILLEGAL_PARAMETER_VALUE)
    );
    assert_eq!(RX_DMA_START_NO_BUS_R3, high_word_marked(1, LV1_NO_ENTRY));
    assert_eq!(RX_DMA_START_NO_DEVICE_R3, high_word_marked(2, LV1_NO_ENTRY));
    assert_eq!(
        RX_DMA_START_R6_R3,
        high_word_marked(8, LV1_ILLEGAL_PARAMETER_VALUE)
    );
    assert_eq!(RX_DMA_START_WRONG_STATE_R3, 0xFFFF_FFF5);
    assert_eq!(RX_DMA_START_BUSY_R3, 0xFFFF_FFF7);
}

/// [OFW-4.93 lv1 a:0x308864-0x308878] compares all 64 bits of r3 and r4.
#[test]
fn the_rx_dma_start_device_checks_run_range_then_bus_then_device() {
    let cases = [
        (5, 1, Some(RX_DMA_START_BUS_RANGE_R3)),
        ((1 << 32) | 1, 0, Some(RX_DMA_START_BUS_RANGE_R3)),
        (u64::MAX, 0, Some(RX_DMA_START_BUS_RANGE_R3)),
        (0, 0, Some(RX_DMA_START_NO_BUS_R3)),
        (4, 1, Some(RX_DMA_START_NO_BUS_R3)),
        (1, 1, Some(RX_DMA_START_NO_DEVICE_R3)),
        (1, 1 << 32, Some(RX_DMA_START_NO_DEVICE_R3)),
        (1, 0, None),
    ];
    assert_eq!(cases.len(), 8);
    for (bus, device, r3) in cases {
        assert_eq!(
            rx_dma_start_device_r3(bus, device),
            r3,
            "bus {bus:#x} device {device:#x}"
        );
    }
}

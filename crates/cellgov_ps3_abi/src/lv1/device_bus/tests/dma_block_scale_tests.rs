use super::*;
use crate::lv1::device_bus::{DMA_STORAGE_DEVICE, STORAGE_BUS};

#[test]
fn only_the_bus_and_the_device_of_one_row_together_have_its_block_scale() {
    let rows = [
        (1, 0, Some(0)),
        (1, 3, None),
        (1, DMA_STORAGE_DEVICE, None),
        (STORAGE_BUS, 0, None),
        (STORAGE_BUS, DMA_STORAGE_DEVICE, Some(0x80)),
    ];
    for (bus, device, scale) in rows {
        assert_eq!(
            dma_block_scale(bus, device),
            scale,
            "bus {bus} device {device}"
        );
    }
}

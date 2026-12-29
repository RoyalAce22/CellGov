use super::*;
use crate::lv1::device_bus::STORAGE_BUS;

#[test]
fn only_the_bus_and_the_device_of_one_row_together_have_its_block_scale() {
    let rows = [
        (1, 0, Some(0)),
        (1, 3, None),
        (1, 4, None),
        (STORAGE_BUS, 0, Some(0x80)),
        (STORAGE_BUS, 1, None),
        (STORAGE_BUS, 2, Some(0x80)),
        (STORAGE_BUS, 4, Some(0x80)),
    ];
    for (bus, device, scale) in rows {
        assert_eq!(
            dma_block_scale(bus, device),
            scale,
            "bus {bus} device {device}"
        );
    }
}

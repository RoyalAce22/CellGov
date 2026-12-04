use super::*;
use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The r3 of a check whose high word holds `bits`.
fn marked(bits: u64, status: i64) -> u64 {
    (bits << 32) | zero_extended(status)
}

/// [OFW-4.93 lv1 a:0x306D50-0x306D5C] `li 1; sldi 32; oris 0xffff; ori 0xffef`;
/// [OFW-4.93 lv1 a:0x236420-0x236428] mark 1 and -6;
/// [OFW-4.93 lv1 a:0x236538] -11 with mark 0;
/// [OFW-4.93 lv1 a:0x237240-0x23724C] `li 4; sldi 32; oris 0xffff; ori 0xffef`;
/// [OFW-4.93 lv1 a:0x228B58-0x228B5C] mark 3 and -6;
/// [OFW-4.93 lv1 a:0x237200-0x23720C] sets bit (mark + 31).
#[test]
fn each_mmio_unmap_check_r3_puts_its_mark_over_its_status() {
    let cases = [
        (
            MMIO_UNMAP_BUS_RANGE_R3,
            marked(1, LV1_ILLEGAL_PARAMETER_VALUE),
        ),
        (MMIO_UNMAP_NO_BUS_R3, marked(1, LV1_NO_ENTRY)),
        (MMIO_UNMAP_NOT_OPEN_R3, 0x0000_0000_FFFF_FFF5),
        (
            MMIO_UNMAP_DEVICE_0_R3,
            marked(4, LV1_ILLEGAL_PARAMETER_VALUE),
        ),
        (MMIO_UNMAP_NO_MAPPING_R3, marked(4, LV1_NO_ENTRY)),
    ];
    assert_eq!(cases.len(), 5);
    for (r3, expected) in cases {
        assert_eq!(r3, expected, "{r3:#x}");
    }
}

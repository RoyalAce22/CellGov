use super::*;
use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The r3 of a check that stores `mark` (1 or more): the unmap function
/// zero-extends the status and sets bit (mark + 31).
fn marked(mark: u32, status: i64) -> u64 {
    (1u64 << (mark + 31)) | zero_extended(status)
}

/// [OFW-4.93 lv1 a:0x30675C-0x306768] `li 1; sldi 32; oris 0xffff; ori 0xffef`;
/// [OFW-4.93 lv1 a:0x236420-0x236428] mark 1 and -6;
/// [OFW-4.93 lv1 a:0x236538] -11 with mark 0;
/// [OFW-4.93 lv1 a:0x226680-0x226684] mark 3 and -6;
/// [OFW-4.93 lv1 a:0x226644-0x226648] mark 3 and -17;
/// [OFW-4.93 lv1 a:0x226634-0x226638] mark 4 and -17;
/// [OFW-4.93 lv1 a:0x236CB4-0x236CCC] sets bit (mark + 31).
#[test]
fn each_dma_unmap_check_r3_puts_its_mark_over_its_status() {
    let cases = [
        (
            DMA_UNMAP_BUS_RANGE_R3,
            marked(1, LV1_ILLEGAL_PARAMETER_VALUE),
        ),
        (DMA_UNMAP_NO_BUS_R3, marked(1, LV1_NO_ENTRY)),
        (DMA_UNMAP_NOT_OPEN_R3, 0x0000_0000_FFFF_FFF5),
        (DMA_UNMAP_NO_MAPPING_R3, marked(3, LV1_NO_ENTRY)),
        (DMA_UNMAP_ADDRESS_R3, marked(3, LV1_ILLEGAL_PARAMETER_VALUE)),
        (DMA_UNMAP_LENGTH_R3, marked(4, LV1_ILLEGAL_PARAMETER_VALUE)),
    ];
    assert_eq!(cases.len(), 6);
    for (r3, expected) in cases {
        assert_eq!(r3, expected, "{r3:#x}");
    }
}

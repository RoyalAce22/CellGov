use super::*;
use crate::lv1::status::{zero_extended, LV1_BUSY, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The r3 of a check that stores `mark` (1 or more): the free function
/// zero-extends the status and sets bit (mark + 31).
fn marked(mark: u32, status: i64) -> u64 {
    (1u64 << (mark + 31)) | zero_extended(status)
}

/// [OFW-4.93 lv1 a:0x306A58-0x306A64] `li 1; sldi 32; oris 0xffff; ori 0xffef`;
/// [OFW-4.93 lv1 a:0x236420-0x236428] mark 1 and -6;
/// [OFW-4.93 lv1 a:0x236538] -11 with mark 0;
/// [OFW-4.93 lv1 a:0x2263BC-0x2263C4] mark 3 and -6;
/// [OFW-4.93 lv1 a:0x22635C-0x226364] mark 3 and -17;
/// [OFW-4.93 lv1 a:0x2276BC] -9, with mark 3 [OFW-4.93 lv1 a:0x22631C-0x226320];
/// [OFW-4.93 lv1 a:0x236ED8-0x236EE4] sets bit (mark + 31).
#[test]
fn each_dma_free_check_r3_puts_its_mark_over_its_status() {
    let cases = [
        (
            DMA_FREE_BUS_RANGE_R3,
            marked(1, LV1_ILLEGAL_PARAMETER_VALUE),
        ),
        (DMA_FREE_NO_BUS_R3, marked(1, LV1_NO_ENTRY)),
        (DMA_FREE_NOT_OPEN_R3, 0x0000_0000_FFFF_FFF5),
        (DMA_FREE_NO_REGION_R3, marked(3, LV1_NO_ENTRY)),
        (DMA_FREE_ADDRESS_R3, marked(3, LV1_ILLEGAL_PARAMETER_VALUE)),
        (DMA_FREE_BUSY_R3, marked(3, LV1_BUSY)),
    ];
    assert_eq!(cases.len(), 6);
    for (r3, expected) in cases {
        assert_eq!(r3, expected, "{r3:#x}");
    }
}

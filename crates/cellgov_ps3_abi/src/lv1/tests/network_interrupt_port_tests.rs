use super::*;
use crate::lv1::status::{zero_extended, LV1_BUSY, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The r3 of a check whose high word holds `mark`.
fn marked(mark: u64, status: i64) -> u64 {
    (mark << 32) | zero_extended(status)
}

/// - [OFW-4.93 lv1 a:0x305E40-0x305E4C] `li 1; sldi 32; oris 0xffff; ori 0xffef`.
/// - [OFW-4.93 lv1 a:0x236420-0x236424] mark 1 and -6, which
///   [OFW-4.93 lv1 a:0x236AFC-0x236B18] puts in the high word.
/// - [OFW-4.93 lv1 a:0x236538] -11 with mark 0.
/// - [OFW-4.93 lv1 a:0x236AB4-0x236AE0] `li 8; sldi 32; oris 0xffff; ori 0xfffa`.
/// - [OFW-4.93 lv1 a:0x236BD8-0x236BE4] `li 8; sldi 32; oris 0xffff; ori 0xfff7`.
/// - [OFW-4.93 lv1 a:0x236BEC-0x236BF8] `li 4; sldi 32; oris 0xffff; ori 0xfffa`.
#[test]
fn each_interrupt_port_check_r3_puts_its_mark_over_its_status() {
    let cases = [
        (
            INTERRUPT_PORT_BUS_RANGE_R3,
            marked(1, LV1_ILLEGAL_PARAMETER_VALUE),
        ),
        (INTERRUPT_PORT_NO_BUS_R3, marked(1, LV1_NO_ENTRY)),
        (INTERRUPT_PORT_NOT_OPEN_R3, 0x0000_0000_FFFF_FFF5),
        (INTERRUPT_PORT_R6_R3, marked(8, LV1_NO_ENTRY)),
        (INTERRUPT_PORT_BUSY_R3, marked(8, LV1_BUSY)),
        (INTERRUPT_PORT_NO_PORT_R3, marked(4, LV1_NO_ENTRY)),
    ];
    assert_eq!(cases.len(), 6);
    for (r3, expected) in cases {
        assert_eq!(r3, expected, "0x{expected:016X}");
    }
}

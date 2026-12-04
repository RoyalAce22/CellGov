use super::*;
use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The r3 of a check whose high word holds `mark`.
fn marked(mark: u64, status: i64) -> u64 {
    (mark << 32) | zero_extended(status)
}

/// - [OFW-4.93 lv1 a:0x305CDC-0x305CE8] `li 1; sldi 32; oris 0xffff; ori 0xffef`.
/// - [OFW-4.93 lv1 a:0x236854-0x236880] `li 8; sldi 32; oris 0xffff; ori 0xfffa`.
/// - [OFW-4.93 lv1 a:0x2368F4-0x236900] `li 4; sldi 32; oris 0xffff; ori 0xfffa`.
#[test]
fn each_disconnect_port_check_r3_puts_its_mark_over_its_status() {
    let cases = [
        (
            DISCONNECT_PORT_BUS_RANGE_R3,
            marked(1, LV1_ILLEGAL_PARAMETER_VALUE),
        ),
        (DISCONNECT_PORT_INTERRUPT_R3, marked(8, LV1_NO_ENTRY)),
        (DISCONNECT_PORT_NO_PORT_R3, marked(4, LV1_NO_ENTRY)),
    ];
    assert_eq!(cases.len(), 3);
    for (r3, expected) in cases {
        assert_eq!(r3, expected, "0x{expected:016X}");
    }
}

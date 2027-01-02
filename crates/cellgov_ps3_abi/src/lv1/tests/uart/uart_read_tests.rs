use super::*;
use crate::lv1::status::{zero_extended, LV1_NO_ENTRY, LV1_TYPE_MISMATCH};

#[test]
fn the_port_refusal_marks_r3_and_the_region_refusals_mark_r4() {
    // [OFW-4.93 lv1 a:0x2F4604-0x2F4610]
    assert_eq!(
        READ_VIRTUAL_UART_NO_PORT_R3,
        (1 << 32) | zero_extended(LV1_NO_ENTRY)
    );
    // [OFW-4.93 lv1 a:0x2F4618-0x2F4624]
    assert_eq!(
        READ_VIRTUAL_UART_NO_REGION_R3,
        (2 << 32) | zero_extended(LV1_NO_ENTRY)
    );
    // [OFW-4.93 lv1 a:0x2F462C-0x2F4638]
    assert_eq!(
        READ_VIRTUAL_UART_REGION_R3,
        (2 << 32) | zero_extended(LV1_TYPE_MISMATCH)
    );
}

#[test]
fn the_buffer_address_bound_is_2_to_the_62_less_1() {
    // [OFW-4.93 lv1 a:0x2F4344-0x2F4348]
    assert_eq!(VIRTUAL_UART_READ_ADDRESS_MAX, (1u64 << 62) - 1);
}

use super::*;
use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// lv1 builds the three refusals as `(1 << 32) | 0xFFFFFFFA`,
/// `(2 << 32) | 0xFFFFFFFA` and `(4 << 32) | 0xFFFFFFEF`
/// [OFW-4.93 lv1 a:0x2F4038-0x2F4044] [OFW-4.93 lv1 a:0x2F3DF8-0x2F3E04]
/// [OFW-4.93 lv1 a:0x2F40EC-0x2F40F8].
#[test]
fn the_set_param_refusals_mark_r3_r4_and_r5() {
    assert_eq!(
        SET_VIRTUAL_UART_PARAM_NO_PORT_R3,
        (1 << 32) | zero_extended(LV1_NO_ENTRY)
    );
    assert_eq!(
        SET_VIRTUAL_UART_PARAM_NO_PARAM_R3,
        (2 << 32) | zero_extended(LV1_NO_ENTRY)
    );
    assert_eq!(
        SET_VIRTUAL_UART_PARAM_MASK_R3,
        (4 << 32) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE)
    );
}

/// The ids are the first three of Linux `enum vuart_param`. The worker
/// refuses an r4 above 2 [OFW-4.93 lv1 a:0x2F3CFC-0x2F3D08], and a mask
/// with a bit above bit 2 [OFW-4.93 lv1 a:0x2F3F40-0x2F3F48].
#[test]
fn the_settable_ids_are_0_to_2_and_the_mask_bound_is_7() {
    assert_eq!(VIRTUAL_UART_PARAM_TX_TRIGGER, 0);
    assert_eq!(VIRTUAL_UART_PARAM_RX_TRIGGER, 1);
    assert_eq!(VIRTUAL_UART_PARAM_INTERRUPT_MASK, 2);
    assert_eq!(VIRTUAL_UART_SET_PARAM_MAX, 2);
    assert_eq!(VIRTUAL_UART_INTERRUPT_MASK_MAX, 7);
}

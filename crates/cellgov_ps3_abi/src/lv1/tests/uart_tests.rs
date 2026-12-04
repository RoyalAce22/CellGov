use super::*;
use crate::lv1::status::{
    zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY, LV1_TYPE_MISMATCH, LV1_WRONG_STATE,
};

#[test]
fn each_refusal_marks_r3_or_is_zero_extended() {
    let marked_r3 = |status: i64| (1u64 << 32) | zero_extended(status);
    assert_eq!(
        CONFIGURE_VIRTUAL_UART_IRQ_NO_REGION_R3,
        marked_r3(LV1_NO_ENTRY)
    );
    assert_eq!(
        CONFIGURE_VIRTUAL_UART_IRQ_REGION_R3,
        marked_r3(LV1_TYPE_MISMATCH)
    );
    assert_eq!(
        CONFIGURE_VIRTUAL_UART_IRQ_PAGE_R3,
        marked_r3(LV1_ILLEGAL_PARAMETER_VALUE)
    );
    assert_eq!(
        CONFIGURE_VIRTUAL_UART_IRQ_CONFIGURED_R3,
        zero_extended(LV1_WRONG_STATE)
    );
}

#[test]
fn the_address_bound_is_two_to_the_62_less_one() {
    assert_eq!(VIRTUAL_UART_IRQ_ADDRESS_MAX, (1 << 62) - 1);
}

/// lv1 compares the page of the first byte with the page of the byte at
/// +32 [OFW-4.93 lv1 a:0x2F292C-0x2F2940], so a bitmap that ends at a page
/// end fails.
#[test]
fn a_bitmap_passes_the_page_test_only_when_its_next_byte_shares_its_page() {
    let cases: &[(u64, bool)] = &[
        (0x0037_dc68, true),
        (0x0037_d000, true),
        (0x0037_dfdf, true),
        (0x0037_dfe0, false),
        (0x0037_dff8, false),
        (0x0037_e000, true),
        (u64::MAX - 8, false),
    ];
    assert_eq!(cases.len(), 7);
    for &(address, passes) in cases {
        assert_eq!(
            virtual_uart_irq_bitmap_in_small_page(address),
            passes,
            "{address:#x}"
        );
    }
}

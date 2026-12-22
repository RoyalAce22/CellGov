use super::*;
use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

#[test]
fn the_class_r3_is_illegal_parameter_value_marked_for_r4() {
    // [OFW-4.93 lv1 a:0x2FE194-0x2FE1A0]
    assert_eq!(
        CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3,
        (2 << 32) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE)
    );
}

#[test]
fn the_object_r3_is_no_entry_marked_for_r3() {
    // [OFW-4.93 lv1 a:0x2FE128-0x2FE134]
    assert_eq!(
        CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3,
        (1 << 32) | zero_extended(LV1_NO_ENTRY)
    );
}

#[test]
fn the_method_acts_only_on_bit_32_from_the_low_end_of_the_doubleword_at_184() {
    let kept = |flags: u64| (flags << 31).rotate_left(33) & 0xFFFF_FFFF_0000_0000;
    assert_eq!(kept(u64::MAX), CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT);
    assert_eq!(
        kept(CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT),
        CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT
    );
    assert_eq!(kept(!CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT), 0);
}

#[test]
fn a_type_1_spe_does_not_hold_the_active_bit() {
    assert_eq!(
        LOGICAL_SPE_TYPE_1_FLAGS & CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT,
        0
    );
}

#[test]
fn construct_gives_184_the_value_it_gives_192() {
    // The type 1 worker copies r7 to r8 before it calls the SPE constructor
    // [OFW-4.93 lv1 a:0x315928-0x315940].
    assert_eq!(LOGICAL_SPE_TYPE_1_FLAGS, LOGICAL_SPE_TYPE_1_STATE);
}

#[test]
fn only_a_running_type_1_spe_holds_the_active_bit() {
    // [OFW-4.93 lv1 a:0x2FA2C0-0x2FA2D8]
    assert_eq!(
        LOGICAL_SPE_TYPE_1_STARTED_FLAGS & CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT,
        0
    );
    assert_eq!(
        LOGICAL_SPE_TYPE_1_RUNNING_FLAGS & CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT,
        CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT
    );
}

#[test]
fn no_type_1_value_holds_a_busy_bit() {
    // The lock helper tests bits 36 to 38 [OFW-4.93 lv1 a:0x2F9A98-0x2F9AA8].
    assert_eq!(
        SPE_CALL_BUSY_BITS & DESTRUCT_LOGICAL_SPE_BUSY_BIT,
        DESTRUCT_LOGICAL_SPE_BUSY_BIT
    );
    for flags in [
        LOGICAL_SPE_TYPE_1_FLAGS,
        LOGICAL_SPE_TYPE_1_STARTED_FLAGS,
        LOGICAL_SPE_TYPE_1_RUNNING_FLAGS,
    ] {
        assert_eq!(flags & SPE_CALL_BUSY_BITS, 0, "{flags:#x}");
    }
}

use super::*;
use crate::lv1::call::{self, CallSource, CLEAR_SPE_INTERRUPT_STATUS};
use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};
use crate::lv1::table::{table_entry, TableEntry};

#[test]
fn clear_spe_interrupt_status_carries_its_header_row() {
    assert_eq!(CLEAR_SPE_INTERRUPT_STATUS, 66);
    let row =
        call::lookup(CLEAR_SPE_INTERRUPT_STATUS).map(|c| (c.name, c.inputs, c.outputs, c.source));
    assert_eq!(
        row,
        Some(("clear_spe_interrupt_status", 4, 0, CallSource::Linux))
    );
}

#[test]
fn the_4_93_handler_is_the_live_table_entry_of_66() {
    let handler = clear_spe_interrupt_status_handler("4.93").expect("the 4.93 handler");
    assert_eq!(handler.handler, 0x2FE208);
    assert_eq!(
        table_entry("4.93", CLEAR_SPE_INTERRUPT_STATUS),
        Some(TableEntry::Handler(handler.handler))
    );
    assert_eq!(clear_spe_interrupt_status_handler("4.92"), None);
}

/// lv1 builds the class r3 from 2 shifted left by 32, with the low word
/// of `LV1_ILLEGAL_PARAMETER_VALUE` [OFW-4.93 lv1 a:0x2FE194-0x2FE1A0].
#[test]
fn the_class_r3_is_illegal_parameter_value_marked_for_r4() {
    assert_eq!(
        CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3,
        (2 << 32) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE)
    );
}

/// lv1 builds the object r3 from 1 shifted left by 32, with the low word
/// of `LV1_NO_ENTRY` [OFW-4.93 lv1 a:0x2FE128-0x2FE134].
#[test]
fn the_object_r3_is_no_entry_marked_for_r3() {
    assert_eq!(
        CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3,
        (1 << 32) | zero_extended(LV1_NO_ENTRY)
    );
}

/// The test at 0x2FA2CC-0x2FA2D0 shifts the doubleword left by 31 and
/// keeps the high word of its rotation by 33: only bit 32 counted from
/// the low end survives.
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

/// The type 1 worker copies r7 to r8 before it calls the SPE constructor
/// [OFW-4.93 lv1 a:0x315928-0x315940].
#[test]
fn construct_gives_184_the_value_it_gives_192() {
    assert_eq!(LOGICAL_SPE_TYPE_1_FLAGS, LOGICAL_SPE_TYPE_1_STATE);
}

/// Only the scheduler's value holds the bit that the clear method needs
/// [OFW-4.93 lv1 a:0x2FA2C0-0x2FA2D8].
#[test]
fn only_a_running_type_1_spe_holds_the_active_bit() {
    assert_eq!(
        LOGICAL_SPE_TYPE_1_STARTED_FLAGS & CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT,
        0
    );
    assert_eq!(
        LOGICAL_SPE_TYPE_1_RUNNING_FLAGS & CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT,
        CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT
    );
}

/// The lock helper tests bits 36 to 38 [OFW-4.93 lv1 a:0x2F9A98-0x2F9AA8].
/// No type 1 value that construct, start or the scheduler stores holds
/// one of them.
#[test]
fn no_type_1_value_holds_a_busy_bit() {
    const BUSY_BITS: u64 = 0x0000_0070_0000_0000;
    assert_eq!(
        BUSY_BITS & DESTRUCT_LOGICAL_SPE_BUSY_BIT,
        DESTRUCT_LOGICAL_SPE_BUSY_BIT
    );
    for flags in [
        LOGICAL_SPE_TYPE_1_FLAGS,
        LOGICAL_SPE_TYPE_1_STARTED_FLAGS,
        LOGICAL_SPE_TYPE_1_RUNNING_FLAGS,
    ] {
        assert_eq!(flags & BUSY_BITS, 0, "{flags:#x}");
    }
}

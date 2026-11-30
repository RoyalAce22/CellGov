use super::*;
use crate::lv1::call::{self, CallSource, DISCONNECT_IRQ_PLUG_EXT};
use crate::lv1::status::{zero_extended, LV1_WRONG_STATE};
use crate::lv1::table::{table_entry, TableEntry};

/// The row is the `LV1_CALL` row of Linux `lv1call.h` for 17.
#[test]
fn disconnect_irq_plug_ext_carries_its_header_number_name_and_counts() {
    assert_eq!(DISCONNECT_IRQ_PLUG_EXT, 17);
    let row =
        call::lookup(DISCONNECT_IRQ_PLUG_EXT).map(|c| (c.name, c.inputs, c.outputs, c.source));
    assert_eq!(
        row,
        Some(("disconnect_irq_plug_ext", 3, 0, CallSource::Linux))
    );
}

#[test]
fn the_4_93_disconnect_handler_is_the_live_table_entry_of_17() {
    let handler = irq_plug_handler("4.93").expect("the 4.93 handlers");
    assert_eq!(handler.disconnect, 0x2E9A74);
    assert_eq!(
        table_entry("4.93", DISCONNECT_IRQ_PLUG_EXT),
        Some(TableEntry::Handler(handler.disconnect))
    );
}

#[test]
fn a_free_plug_is_lv1s_wrong_state_with_r5_marked() {
    assert_eq!(
        IRQ_PLUG_FREE_R3 & 0xFFFF_FFFF,
        zero_extended(LV1_WRONG_STATE)
    );
    assert_eq!(IRQ_PLUG_FREE_R3 >> 32, 1 << 2);
}

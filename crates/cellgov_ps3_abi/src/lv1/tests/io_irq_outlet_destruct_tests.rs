use super::*;
use crate::lv1::call::{self, CallSource, DESTRUCT_IO_IRQ_OUTLET};
use crate::lv1::table::{table_entry, TableEntry};

/// The row is the `LV1_CALL` row of Linux `lv1call.h` for 121.
#[test]
fn destruct_io_irq_outlet_carries_its_header_number_name_and_counts() {
    assert_eq!(DESTRUCT_IO_IRQ_OUTLET, 121);
    let row = call::lookup(DESTRUCT_IO_IRQ_OUTLET).map(|c| (c.name, c.inputs, c.outputs, c.source));
    assert_eq!(
        row,
        Some(("destruct_io_irq_outlet", 1, 0, CallSource::Linux))
    );
}

#[test]
fn the_4_93_destruct_handler_is_the_live_table_entry_of_121() {
    let handler = io_irq_outlet_handler("4.93").expect("the 4.93 handlers");
    assert_eq!(handler.destruct, 0x2BFC70);
    assert_eq!(
        table_entry("4.93", DESTRUCT_IO_IRQ_OUTLET),
        Some(TableEntry::Handler(handler.destruct))
    );
}

/// [OFW-4.93 lv1 a:0x2BFE1C-0x2BFE28] `li 1; sldi 32; oris 0xffff; ori 0xfffa`.
#[test]
fn a_failed_destruct_check_returns_no_entry_with_r3_marked() {
    assert_eq!(IO_IRQ_OUTLET_DESTRUCT_NO_ENTRY_R3, 0x0000_0001_FFFF_FFFA);
}

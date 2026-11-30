use super::*;
use crate::lv1::call::{self, CallSource, DESTRUCT_EVENT_RECEIVE_PORT};
use crate::lv1::table::{table_entry, TableEntry};

/// The row is the `LV1_CALL` row of Linux `lv1call.h` for 19.
#[test]
fn destruct_event_receive_port_carries_its_header_number_name_and_counts() {
    assert_eq!(DESTRUCT_EVENT_RECEIVE_PORT, 19);
    let row =
        call::lookup(DESTRUCT_EVENT_RECEIVE_PORT).map(|c| (c.name, c.inputs, c.outputs, c.source));
    assert_eq!(
        row,
        Some(("destruct_event_receive_port", 1, 0, CallSource::Linux))
    );
}

#[test]
fn the_4_93_destruct_handler_is_the_live_table_entry_of_19() {
    let handler = event_receive_port_handler("4.93").expect("the 4.93 handlers");
    assert_eq!(handler.destruct, 0x2EF31C);
    assert_eq!(
        table_entry("4.93", DESTRUCT_EVENT_RECEIVE_PORT),
        Some(TableEntry::Handler(handler.destruct))
    );
}

/// [OFW-4.93 lv1 a:0x2E22A0-0x2E22AC] `li 1; sldi 32; oris 0xffff; ori 0xfffa`.
#[test]
fn a_failed_destruct_lookup_returns_no_entry_with_r3_marked() {
    assert_eq!(EVENT_PORT_DESTRUCT_NO_ENTRY_R3, 0x0000_0001_FFFF_FFFA);
}

use super::*;
use crate::lv1::call::{self, CallSource, DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT};
use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};
use crate::lv1::table::{table_entry, TableEntry};

/// The r3 of a check whose high word holds `mark`.
fn marked(mark: u64, status: i64) -> u64 {
    (mark << 32) | zero_extended(status)
}

/// The row is the `LV1_CALL` row of Linux `lv1call.h` for 198.
#[test]
fn disconnect_interrupt_event_receive_port_carries_its_header_number_name_and_counts() {
    assert_eq!(DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT, 198);
    let row = call::lookup(DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT)
        .map(|c| (c.name, c.inputs, c.outputs, c.source));
    assert_eq!(
        row,
        Some((
            "disconnect_interrupt_event_receive_port",
            4,
            0,
            CallSource::Linux
        ))
    );
}

#[test]
fn the_4_93_handler_is_the_live_table_entry_of_198() {
    assert_eq!(DISCONNECT_PORT_HANDLERS.len(), 1);
    let handler = disconnect_port_handler("4.93").expect("the 4.93 handler");
    assert_eq!(handler.handler, 0x305B8C);
    assert_eq!(
        table_entry("4.93", DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT),
        Some(TableEntry::Handler(handler.handler))
    );
}

#[test]
fn no_disconnect_port_handler_row_exists_for_a_firmware_whose_lv1_is_not_read() {
    for firmware in ["3.70", "4.92", ""] {
        assert_eq!(disconnect_port_handler(firmware), None, "{firmware:?}");
    }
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

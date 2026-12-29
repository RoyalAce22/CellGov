//! The virtual UART group hashes each changed EEPROM byte as one object of
//! its own lane source.

use super::*;
use crate::group::uart::{UartChange, UartState};
use cellgov_mem::lanes::{contribution, LaneIndex};

#[test]
fn eeprom_sync_term_covers_each_changed_byte_and_no_byte_with_its_first_value() {
    // The first value of the byte at 0x48C1B is 1.
    // Facts: `topic:lv1.uart.eeprom_bytes`.
    let term = |offset: u64, value| {
        let lane = |field, value| contribution(LaneIndex::new(245, offset, field, 0), value);
        lane(0, 1).wrapping_add(lane(1, value))
    };
    let rows = [
        (0x48C1B, 0x93, term(0x48C1B, 0x93)),
        (0x48C1B, 0, term(0x48C1B, 0)),
        (
            0x48C1C,
            0x55,
            term(0x48C1B, 0).wrapping_add(term(0x48C1C, 0x55)),
        ),
        (0x48C1B, 1, term(0x48C1C, 0x55)),
        (0x48C1C, 0, 0),
    ];
    let mut state = UartState::default();
    for (offset, value, sum) in rows {
        state.apply(UartChange::EepromWritten(EepromWrite { offset, value }));
        assert_eq!(state.sync_term(), sum, "{offset:#x} {value:#x}");
    }
    assert_eq!(state, UartState::default());
}

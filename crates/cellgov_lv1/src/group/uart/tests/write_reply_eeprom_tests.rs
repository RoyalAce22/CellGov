//! One hypervisor takes a row of EEPROM requests, and a later read sees
//! an earlier write.

use super::*;

#[test]
fn a_written_eeprom_byte_comes_back_from_each_later_read_of_its_offset() {
    // The shell writes a word of the EEPROM as four of these requests and
    // reads it the same way. Facts: `topic:lv1.uart.eeprom_bytes`.
    // Columns: the request, the offset, the byte that it sends and the byte
    // of the reply.
    let rows = [
        (0x600B, 0x48C1B, 0, 1),
        (0x600B, 0x48C1C, 0, 0),
        (0x600C, 0x48C1B, 0x93, 0x93),
        (0x600B, 0x48C1B, 0, 0x93),
        (0x600B, 0x48C1C, 0, 0),
        (0x600C, 0x48C1B, 0x94, 0x94),
        (0x600B, 0x48C1B, 0, 0x94),
    ];
    let mut hv = hypervisor();
    let mut written = 0;
    for (id, offset, sent, byte) in rows {
        exchange(
            &mut hv,
            &EEPROM_HEADER,
            &eeprom_request(id, offset, sent),
            &eeprom_reply(id, offset, byte),
        );
        written += usize::from(id == 0x600C);
        assert_eq!(hv.sync_term() != 0, written > 0, "{id:#x} {byte:#x}");
    }
}

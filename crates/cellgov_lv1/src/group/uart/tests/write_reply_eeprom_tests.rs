use super::*;

#[test]
fn a_written_eeprom_byte_comes_back_from_each_later_read_of_its_offset() {
    // Facts: `topic:lv1.uart.eeprom_bytes`.
    // lv1 writes no byte at an offset that is not in its list
    // [OFW-4.93 lv1 a:0x4F52AC-0x4F52B8].
    // Columns: the request, the offset, the byte that it sends, and the
    // status and the byte of the reply.
    let rows = [
        (0x600B, 0x48C1B, 0, 0, 1),
        (0x600B, 0x48C1C, 0, 0, 0),
        (0x600C, 0x48C0B, 0x92, 9, 0x92),
        (0x600B, 0x48C0B, 0x91, 9, 0x91),
        (0x600C, 0x48C1B, 0x93, 0, 0x93),
        (0x600B, 0x48C1B, 0, 0, 0x93),
        (0x600B, 0x48C1C, 0, 0, 0),
        (0x600C, 0x48C1B, 0x94, 0, 0x94),
        (0x600B, 0x48C1B, 0, 0, 0x94),
    ];
    let mut hv = hypervisor();
    let mut written = 0;
    for (id, offset, sent, status, byte) in rows {
        exchange(
            &mut hv,
            &EEPROM_HEADER,
            &eeprom_request(id, offset, sent),
            &eeprom_reply(id, offset, status, byte),
        );
        written += usize::from(id == 0x600C && status == 0);
        assert_eq!(hv.sync_term() != 0, written > 0, "{id:#x} {byte:#x}");
    }
}

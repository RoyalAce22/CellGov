use super::*;

#[test]
fn a_block_gives_the_fields_at_their_offsets_and_the_low_word_of_the_product() {
    // [OFW-4.93 lv1 a:0x2615D0] [OFW-4.93 lv1 a:0x26173C-0x261758]
    // [OFW-4.93 lv1 a:0x27254C] [OFW-4.93 lv1 a:0x268DD4-0x268DE0]
    let mut bytes = [0xEE; PACKET_BLOCK_BYTES];
    bytes[0] = 0xA4;
    bytes[7] = 0xE0;
    bytes[32..36].copy_from_slice(&[0, 0, 0, 12]);
    bytes[36..40].copy_from_slice(&[0, 1, 0, 3]);
    bytes[40..44].copy_from_slice(&[0, 1, 0, 0]);
    bytes[44..48].copy_from_slice(&[0, 0, 0, 2]);
    bytes[48..52].copy_from_slice(&[0, 0, 0, 1]);
    let block = PacketBlock::read(&bytes);
    let expected = PacketBlock {
        operation: 0xA4,
        key_class: 0xE0,
        packet_bytes: 12,
        transfer_bytes: 0x3_0000,
        protocol: 2,
        direction: 1,
    };
    assert_eq!(block, expected);
}

#[test]
fn a_sense_status_holds_the_low_4_bits_of_the_key_and_both_code_bytes() {
    // lv1 takes the low 4 bits of byte 2 and all of bytes 12 and 13
    // [OFW-4.93 lv1 a:0x263F0C-0x263F28].
    assert_eq!(INVALID_PACKET_FIELD_COMPLETION, 0x0205_2400);
    // The kernel compares a status with the one for the key 2 and the code
    // 3Ah [OFW-4.93 lv2_kernel a:0x80000000000AC834-0x80000000000AC83C].
    assert_eq!(sense_status(2, 0x3A, 0), 0x0202_3A00);
    assert_eq!(sense_status(0xF5, 0x24, 0x01), 0x0205_2401);
}

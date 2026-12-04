//! Each shared encoder decodes to the instruction it names, with every
//! operand in its own field. The operands are distinct, so a swap shows.

use super::*;
use cellgov_spu::decode::decode;
use cellgov_spu::instruction::SpuInstruction;

#[test]
fn the_form_encoders_place_each_field_where_the_decoder_reads_it() {
    assert_eq!(
        decode(rr(0x0C0, 3, 4, 5)),
        Ok(SpuInstruction::A {
            rt: 3,
            ra: 4,
            rb: 5
        })
    );
    assert_eq!(
        decode(rrr(0xE, 3, 4, 5, 6)),
        Ok(SpuInstruction::Fma {
            rt: 3,
            ra: 4,
            rb: 5,
            rc: 6
        })
    );
    assert_eq!(
        decode(ri10(0x1C, 3, 4, 0x3FE)),
        Ok(SpuInstruction::Ai {
            rt: 3,
            ra: 4,
            imm: -2
        })
    );
    assert_eq!(
        decode(ri16(0x081, 3, 0xFFFE)),
        Ok(SpuInstruction::Il { rt: 3, imm: -2 })
    );
}

#[test]
fn the_named_encoders_take_the_opcode_of_the_named_row() {
    assert_eq!(decode(opcode("lnop")), Ok(SpuInstruction::Lnop));
    assert_eq!(
        decode(rr_named("a", 3, 4, 5)),
        Ok(SpuInstruction::A {
            rt: 3,
            ra: 4,
            rb: 5
        })
    );
    assert_eq!(
        decode(rrr_named("fma", 3, 4, 5, 6)),
        Ok(SpuInstruction::Fma {
            rt: 3,
            ra: 4,
            rb: 5,
            rc: 6
        })
    );
}

#[test]
fn the_channel_encoders_take_the_channel_and_register_in_assembler_order() {
    assert_eq!(
        decode(wrch(21, 3)),
        Ok(SpuInstruction::Wrch { channel: 21, rt: 3 })
    );
    assert_eq!(
        decode(rdch(3, 24)),
        Ok(SpuInstruction::Rdch { rt: 3, channel: 24 })
    );
    assert_eq!(
        decode(rchcnt(3, 29)),
        Ok(SpuInstruction::Rchcnt { rt: 3, channel: 29 })
    );
}

#[test]
fn the_immediate_encoders_decode_to_their_constant_formation_instructions() {
    assert_eq!(
        decode(il(3, 0x8001)),
        Ok(SpuInstruction::Il {
            rt: 3,
            imm: -0x7FFF
        })
    );
    assert_eq!(
        decode(ila(4, 0x3_1234)),
        Ok(SpuInstruction::Ila {
            rt: 4,
            imm: 0x3_1234
        })
    );
    assert_eq!(
        decode(ilhu(5, 0xBEEF)),
        Ok(SpuInstruction::Ilhu { rt: 5, imm: 0xBEEF })
    );
    assert_eq!(
        decode(iohl(6, 0xCAFE)),
        Ok(SpuInstruction::Iohl { rt: 6, imm: 0xCAFE })
    );
}

/// The console probes pass `il rt, u32::MAX` for an all-ones tag mask, so
/// the 16-bit mask must keep the high bits out of the opcode field.
#[test]
fn the_load_immediate_encoder_drops_the_bits_above_sixteen() {
    assert_eq!(
        decode(il(15, u32::MAX)),
        Ok(SpuInstruction::Il { rt: 15, imm: -1 })
    );
}

#[test]
fn the_arithmetic_encoders_decode_to_add_word() {
    assert_eq!(
        decode(a(3, 4, 5)),
        Ok(SpuInstruction::A {
            rt: 3,
            ra: 4,
            rb: 5
        })
    );
    assert_eq!(
        decode(ai(3, 4, 7)),
        Ok(SpuInstruction::Ai {
            rt: 3,
            ra: 4,
            imm: 7
        })
    );
}

#[test]
fn the_load_and_store_encoders_decode_to_their_quadword_forms() {
    assert_eq!(
        decode(lqd(3, 2, 4)),
        Ok(SpuInstruction::Lqd {
            rt: 3,
            ra: 4,
            imm: 2
        })
    );
    assert_eq!(
        decode(stqd(5, 0x3FF, 6)),
        Ok(SpuInstruction::Stqd {
            rt: 5,
            ra: 6,
            imm: -1
        })
    );
    assert_eq!(
        decode(lqa(7, 0x1230)),
        Ok(SpuInstruction::Lqa {
            rt: 7,
            imm: 0x1230 >> 2
        })
    );
    assert_eq!(
        decode(stqa(8, 0x1240)),
        Ok(SpuInstruction::Stqa {
            rt: 8,
            imm: 0x1240 >> 2
        })
    );
}

#[test]
fn the_stop_encoder_keeps_the_signal_type_in_the_low_fourteen_bits() {
    assert_eq!(
        decode(stop(0x2003)),
        Ok(SpuInstruction::Stop { signal: 0x2003 })
    );
    assert_eq!(decode(stop(0)), Ok(SpuInstruction::Stop { signal: 0 }));
}

/// A caller may pass a negative immediate as `u32`; the 10-bit and 18-bit
/// fields must keep the high bits out of the opcode.
#[test]
fn the_ten_and_eighteen_bit_immediate_encoders_drop_the_bits_above_their_field() {
    assert_eq!(
        decode(ai(3, 4, u32::MAX)),
        Ok(SpuInstruction::Ai {
            rt: 3,
            ra: 4,
            imm: -1
        })
    );
    assert_eq!(
        decode(ila(5, u32::MAX)),
        Ok(SpuInstruction::Ila {
            rt: 5,
            imm: 0x3_FFFF
        })
    );
}

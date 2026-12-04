use super::*;
use cellgov_spu::instruction::SpuInstructionKind;

use crate::mirror_checks::{
    assert_raw_case_words_draw_and_structured_words_decode,
    assert_substituted_word_replaces_every_case, assert_zero_case_campaign_refused,
};

#[test]
fn a_substituted_word_replaces_the_generated_word_of_every_case() {
    let nop = 0x4020_007fu32;
    assert_substituted_word_replaces_every_case(
        run_instructions,
        run_instructions_with,
        nop,
        InstructionIdentity::Spu(SpuInstructionKind::Nop),
    );
}

#[test]
fn raw_case_words_are_the_generator_draw_and_structured_case_words_decode() {
    assert_raw_case_words_draw_and_structured_words_decode(instruction_case_words, |word| {
        cellgov_spu::decode::decode(word).is_ok()
    });
}

#[test]
fn a_zero_case_instruction_campaign_is_a_typed_refusal() {
    assert_zero_case_campaign_refused(run_instructions);
}

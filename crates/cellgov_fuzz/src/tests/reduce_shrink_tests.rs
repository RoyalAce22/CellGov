use std::collections::BTreeSet;

use super::*;

/// `addi r3, r4, 5`: the D form with rt = 3 (bits 21 and 22), ra = 4 (bit
/// 18) and si = 5 (bits 0 and 2). Each of these five bits clears to the same
/// kind.
///
/// [PPC-Book1 p:8 s:1.7.4] A D-form word is the six-bit primary opcode first,
/// then two five-bit register fields (RT or RS, then RA), then a sixteen-bit
/// immediate (SI, UI or D) in the last sixteen bits of the word.
/// [PPC-Book1 p:203 s:Appendix J] Primary opcode 14 is addi and 24 is ori;
/// both are D-form.
/// [PPC-Book1 p:51 s:3.3.8] addi with RA = 0 loads the sign-extended
/// immediate on its own. The decoder still files that word as addi, so the
/// ra bit is a same-kind candidate.
const ADDI_R3_R4_FIVE: u32 = (14 << 26) | (3 << 21) | (4 << 16) | 5;
const ORI_R5_R5_ONE: u32 = (24 << 26) | (5 << 21) | (5 << 16) | 1;

/// `il r3, 5`: the RI16 form with rt = 3 (bits 0 and 1) and i16 = 5 (bits 7
/// and 9). The word has four set operand bits, and each one clears to the
/// same kind.
///
/// [SPU-ISA p:52 s:Immediate Load Word] il is RI16: the nine-bit opcode
/// 0x081 first, then the sixteen I16 bits, then RT in the low seven bits.
const IL_R3_FIVE: u32 = (0x081u32 << 23) | (5 << 7) | 3;
const SPU_NOP: u32 = 0x4020_007f;

fn ppu_same_kind(left: u32, right: u32) -> bool {
    let kind = |raw| {
        cellgov_ppu::decode::decode(raw)
            .expect("word decodes")
            .fuzz_descriptor(raw)
            .kind
    };
    kind(left) == kind(right)
}

fn spu_same_kind(left: u32, right: u32) -> bool {
    let kind = |raw| {
        cellgov_spu::decode::decode(raw)
            .expect("word decodes")
            .fuzz_descriptor()
            .kind
    };
    kind(left) == kind(right)
}

/// One interpreter's simplifier and two words whose operand bits it clears.
struct ShrinkCase {
    isa: &'static str,
    simplify: fn(u32) -> Vec<u32>,
    same_kind: fn(u32, u32) -> bool,
    first: u32,
    second: u32,
    /// The operand bits of `first` that clear to the same kind.
    first_bits: &'static [u32],
}

const CASES: [ShrinkCase; 2] = [
    ShrinkCase {
        isa: "PPU",
        simplify: cellgov_ppu::instruction::fuzz::simplify_encoding,
        same_kind: ppu_same_kind,
        first: ADDI_R3_R4_FIVE,
        second: ORI_R5_R5_ONE,
        first_bits: &[0, 2, 18, 21, 22],
    },
    ShrinkCase {
        isa: "SPU",
        simplify: cellgov_spu::fuzz::shrink_instruction,
        same_kind: spu_same_kind,
        first: IL_R3_FIVE,
        second: SPU_NOP,
        first_bits: &[0, 1, 7, 9],
    },
];

#[test]
fn instruction_shrinking_clears_one_operand_bit_of_the_first_word_only() {
    for case in &CASES {
        assert!(shrink_instruction_words(&[], case.simplify).is_empty());

        let candidates = shrink_instruction_words(&[case.first, case.second], case.simplify);

        let mut cleared = BTreeSet::new();
        for candidate in &candidates {
            let ReductionTransform::ClearOperandBit { index, bit } = candidate.transform else {
                panic!(
                    "{}: instruction shrinking dropped a word: {candidate:?}",
                    case.isa
                );
            };
            assert_eq!(index, 0, "{}", case.isa);
            assert_eq!(
                candidate.words,
                vec![case.first & !(1 << bit), case.second],
                "{}",
                case.isa
            );
            assert!(
                (case.same_kind)(candidate.words[0], case.first),
                "{}: bit {bit}",
                case.isa
            );
            cleared.insert(bit);
        }
        assert_eq!(
            cleared,
            case.first_bits.iter().copied().collect::<BTreeSet<u32>>(),
            "{}",
            case.isa
        );
    }
}

#[test]
fn sequence_shrinking_drops_each_word_then_clears_operand_bits() {
    for case in &CASES {
        let words = [case.first, case.second];

        let candidates = shrink_sequence_words(&words, case.simplify);

        assert_eq!(
            candidates[..2],
            [
                ReductionCandidate {
                    transform: ReductionTransform::DropWord { index: 0 },
                    words: vec![case.second],
                },
                ReductionCandidate {
                    transform: ReductionTransform::DropWord { index: 1 },
                    words: vec![case.first],
                },
            ],
            "{}",
            case.isa
        );
        let mut cleared = BTreeSet::new();
        for candidate in &candidates[2..] {
            let ReductionTransform::ClearOperandBit { index, bit } = candidate.transform else {
                panic!(
                    "{}: a drop candidate follows a bit candidate: {candidate:?}",
                    case.isa
                );
            };
            let mut expected = words.to_vec();
            expected[index] &= !(1 << bit);
            assert_eq!(candidate.words, expected, "{}", case.isa);
            assert!(
                (case.same_kind)(candidate.words[index], words[index]),
                "{}: word {index} bit {bit}",
                case.isa
            );
            cleared.insert((index, bit));
        }
        for &bit in case.first_bits {
            assert!(cleared.contains(&(0, bit)), "{}: {cleared:?}", case.isa);
        }
    }
}

#[test]
fn a_single_word_sequence_has_no_drop_candidate() {
    for case in &CASES {
        let candidates = shrink_sequence_words(&[case.first], case.simplify);

        assert!(!candidates.is_empty(), "{}", case.isa);
        assert!(
            candidates.iter().all(|candidate| matches!(
                candidate.transform,
                ReductionTransform::ClearOperandBit { index: 0, .. }
            )),
            "{}",
            case.isa
        );
    }
}

#[test]
fn shrink_candidates_route_each_target_to_its_interpreter_simplifier() {
    let ppu = [ADDI_R3_R4_FIVE, ORI_R5_R5_ONE];
    let spu = [IL_R3_FIVE, SPU_NOP];
    let ppu_simplify = cellgov_ppu::instruction::fuzz::simplify_encoding;
    let spu_simplify = cellgov_spu::fuzz::shrink_instruction;

    assert_eq!(
        shrink_candidates(FuzzTarget::PpuInstruction, &ppu),
        shrink_instruction_words(&ppu, ppu_simplify)
    );
    assert_eq!(
        shrink_candidates(FuzzTarget::PpuSequence, &ppu),
        shrink_sequence_words(&ppu, ppu_simplify)
    );
    assert_eq!(
        shrink_candidates(FuzzTarget::SpuInstruction, &spu),
        shrink_instruction_words(&spu, spu_simplify)
    );
    assert_eq!(
        shrink_candidates(FuzzTarget::SpuSequence, &spu),
        shrink_sequence_words(&spu, spu_simplify)
    );
    assert!(!shrink_candidates(FuzzTarget::PpuInstruction, &ppu).is_empty());
    assert!(!shrink_candidates(FuzzTarget::SpuInstruction, &spu).is_empty());
}

/// A simplifier that offers `0b1011` four rewrites: one cleared bit (kept),
/// two cleared bits, no change, and one cleared bit with another bit set.
fn mixed_simplifier(raw: u32) -> Vec<u32> {
    assert_eq!(raw, 0b1011);
    vec![0b1010, 0b1000, 0b1011, 0b0111]
}

#[test]
fn only_a_rewrite_that_clears_exactly_one_bit_and_sets_none_is_a_candidate() {
    let candidates = shrink_instruction_words(&[0b1011], mixed_simplifier);

    assert_eq!(
        candidates,
        [ReductionCandidate {
            transform: ReductionTransform::ClearOperandBit { index: 0, bit: 0 },
            words: vec![0b1010],
        }]
    );
}

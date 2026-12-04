use std::collections::BTreeSet;

use super::registry::generation_descriptors;
use super::types::SpuGenerationDescriptor;
use crate::instruction::SpuInstructionKind;

fn descriptor(kind: SpuInstructionKind) -> SpuGenerationDescriptor {
    generation_descriptors()
        .into_iter()
        .find(|descriptor| descriptor.kind == kind)
        .expect("a generation descriptor")
}

/// The descriptor's canonical word with its I8 field set to `imm`, RA set
/// to 4 and RT set to 3.
fn with_scale(descriptor: &SpuGenerationDescriptor, imm: u8) -> u32 {
    descriptor.canonical_word & !0x003f_ffff | u32::from(imm) << 14 | 4 << 7 | 3
}

#[test]
fn every_shrink_candidate_of_a_conversion_is_a_word_generation_accepts() {
    // [SPU-ISA p:221 s:9] and [SPU-ISA p:223 s:9]: the cflts and cfltu scale is 173 minus I8.
    // CellGov refuses some cflts input at I8 below 15 and some cfltu input
    // at I8 below 14, and generation keeps those words out. Clearing one I8
    // bit of I8 15 crosses that edge: for cflts every cleared I8 (14, 13,
    // 11, 7) refuses, and for cfltu only I8 14 stays.
    let cases: [(SpuInstructionKind, u8, &[u8]); 3] = [
        (SpuInstructionKind::Cflts, 15, &[]),
        (SpuInstructionKind::Cflts, 16, &[]),
        (SpuInstructionKind::Cfltu, 15, &[14]),
    ];
    for (kind, imm, kept_scales) in cases {
        let descriptor = descriptor(kind);
        let raw = with_scale(&descriptor, imm);
        assert!(descriptor.operands_are_defined(raw), "{kind:?} I8 {imm}");
        let candidates = descriptor.shrink(raw);
        assert!(!candidates.is_empty(), "{kind:?} I8 {imm}");
        for &candidate in &candidates {
            assert!(
                descriptor.operands_are_defined(candidate),
                "{kind:?} I8 {imm}: {candidate:#010x}"
            );
        }
        let shrunk_scales: BTreeSet<u8> = candidates
            .iter()
            .map(|&candidate| (candidate >> 14) as u8)
            .filter(|&scale| scale != imm)
            .collect();
        assert_eq!(
            shrunk_scales,
            kept_scales.iter().copied().collect::<BTreeSet<u8>>(),
            "{kind:?} I8 {imm}"
        );
    }
}

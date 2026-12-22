//! The registry of generation descriptors, one per decoded instruction kind.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_ps3_abi::hw::spu_isa;
use strum::VariantArray;

use crate::instruction::SpuInstructionKind;

use super::classify::sequence_flow;
use super::fields::operand_fields;
use super::support::channel_values;
use super::types::SpuGenerationDescriptor;

/// Lists every SPU instruction recipe in kind order.
pub fn generation_descriptors() -> Vec<SpuGenerationDescriptor> {
    build_generation_descriptors()
}

/// Finds the generation recipe for a decoded word.
pub fn generation_descriptor(raw: u32) -> Option<SpuGenerationDescriptor> {
    let instruction = crate::decode::decode(raw).ok()?;
    let contract = instruction.fuzz_descriptor();
    Some(SpuGenerationDescriptor {
        kind: contract.kind,
        form: contract.form,
        sequence_flow: sequence_flow(contract.outcomes),
        channel_values: channel_values(contract.kind),
        canonical_word: raw,
        operands: operand_fields(raw, instruction, contract),
    })
}

fn build_generation_descriptors() -> Vec<SpuGenerationDescriptor> {
    let mut words = BTreeMap::new();
    for row in spu_isa::SPU_OPCODE_MAP {
        let Ok(instruction) = crate::decode::decode(row.canonical_word()) else {
            continue;
        };
        let kind = SpuInstructionKind::from(instruction);
        words
            .entry(kind)
            .or_insert(row.canonical_word() | canonical_immediate(kind));
    }
    words
        .into_values()
        .filter_map(generation_descriptor)
        .collect()
}

/// Uses scale 0 for conversions because `cflts` and `cfltu` can refuse
/// some inputs when I8 is zero.
fn canonical_immediate(kind: SpuInstructionKind) -> u32 {
    use SpuInstructionKind as K;
    let imm = match kind {
        K::Csflt | K::Cuflt => spu_isa::TO_FLOAT_SCALE_BIAS,
        K::Cflts | K::Cfltu => spu_isa::TO_INTEGER_SCALE_BIAS,
        _ => return 0,
    };
    // [SPU-ISA p:220 s:9] I8 sits in bits 10:17.
    u32::from(imm) << 14
}

/// Lists every decoded SPU kind without consulting generator recipes.
pub fn expected_generation_kinds() -> BTreeSet<SpuInstructionKind> {
    SpuInstructionKind::VARIANTS.iter().copied().collect()
}

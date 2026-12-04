use std::collections::BTreeSet;

use strum::VariantArray;

use crate::fuzz::{generation_descriptors, SpuEncodingForm, SpuOutcomeClass};
use crate::instruction::{SpuInstruction, SpuInstructionKind};

/// One decoded instance of every instruction kind, from the fuzz
/// registry's canonical words.
fn canonical_instances() -> Vec<(SpuInstructionKind, SpuInstruction)> {
    let instances: Vec<(SpuInstructionKind, SpuInstruction)> = generation_descriptors()
        .into_iter()
        .map(|descriptor| {
            let insn = crate::decode::decode(descriptor.canonical_word)
                .unwrap_or_else(|e| panic!("{:?}: {e}", descriptor.kind));
            assert_eq!(SpuInstructionKind::from(insn), descriptor.kind);
            (descriptor.kind, insn)
        })
        .collect();
    let kinds: BTreeSet<SpuInstructionKind> = instances.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(kinds.len(), SpuInstructionKind::VARIANTS.len());
    instances
}

#[test]
fn is_branch_matches_the_fuzz_branch_outcome_for_every_kind() {
    let instances = canonical_instances();
    let by_predicate: BTreeSet<SpuInstructionKind> = instances
        .iter()
        .filter(|(_, insn)| insn.is_branch())
        .map(|(kind, _)| *kind)
        .collect();
    let by_outcome: BTreeSet<SpuInstructionKind> = instances
        .iter()
        .filter(|(_, insn)| {
            insn.fuzz_descriptor()
                .outcomes
                .contains(&SpuOutcomeClass::Branch)
        })
        .map(|(kind, _)| *kind)
        .collect();
    assert!(by_outcome.contains(&SpuInstructionKind::Br));
    assert_eq!(by_predicate, by_outcome);
}

#[test]
fn is_channel_access_matches_the_channel_encoding_form_for_every_kind() {
    let instances = canonical_instances();
    let by_predicate: BTreeSet<SpuInstructionKind> = instances
        .iter()
        .filter(|(_, insn)| insn.is_channel_access())
        .map(|(kind, _)| *kind)
        .collect();
    let by_form: BTreeSet<SpuInstructionKind> = instances
        .iter()
        .filter(|(_, insn)| insn.fuzz_descriptor().form == SpuEncodingForm::Channel)
        .map(|(kind, _)| *kind)
        .collect();
    assert!(by_form.contains(&SpuInstructionKind::Rdch));
    assert_eq!(by_predicate, by_form);
}

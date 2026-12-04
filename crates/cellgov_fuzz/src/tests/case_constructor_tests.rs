use super::*;

#[test]
fn a_structured_eligible_case_holds_state_preconditions_and_the_contract() {
    let assessment = CaseAssessment::eligible_for(
        GenerationStrategy::Structured,
        BTreeSet::from([CaseFeature::OperandAlias]),
    );

    assert_eq!(assessment.eligibility, CaseEligibility::Eligible);
    assert_eq!(
        assessment.reasons,
        BTreeSet::from([
            EligibilityReason::InterpreterContract,
            EligibilityReason::StatePreconditions,
        ])
    );
    assert_eq!(
        assessment.features,
        BTreeSet::from([CaseFeature::OperandAlias])
    );
}

#[test]
fn a_raw_word_eligible_case_holds_decoder_robustness_and_the_contract() {
    let assessment = CaseAssessment::eligible_for(GenerationStrategy::RawWords, BTreeSet::new());

    assert_eq!(assessment.eligibility, CaseEligibility::Eligible);
    assert_eq!(
        assessment.reasons,
        BTreeSet::from([
            EligibilityReason::InterpreterContract,
            EligibilityReason::DecoderRobustness,
        ])
    );
    assert!(assessment.features.is_empty());
}

#[test]
fn a_named_fault_boundary_adds_its_feature_and_keeps_the_given_features() {
    let assessment =
        CaseAssessment::named_fault_boundary(BTreeSet::from([CaseFeature::MappedMemory]));

    assert_eq!(assessment.eligibility, CaseEligibility::Eligible);
    assert_eq!(
        assessment.reasons,
        BTreeSet::from([
            EligibilityReason::InterpreterContract,
            EligibilityReason::NamedFaultBoundary,
        ])
    );
    assert_eq!(
        assessment.features,
        BTreeSet::from([CaseFeature::MappedMemory, CaseFeature::NamedFaultBoundary])
    );
}

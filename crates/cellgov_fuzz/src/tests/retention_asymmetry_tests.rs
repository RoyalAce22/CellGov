use super::CrossReferenceAsymmetry;

fn never(_: &u32) -> bool {
    false
}

fn always(_: &u32) -> bool {
    true
}

#[test]
fn from_replay_with_no_difference_is_none() {
    assert_eq!(
        CrossReferenceAsymmetry::from_replay(false, CrossReferenceAsymmetry::None, false),
        CrossReferenceAsymmetry::None
    );
}

#[test]
fn from_replay_with_only_a_state_difference_is_state() {
    assert_eq!(
        CrossReferenceAsymmetry::from_replay(true, CrossReferenceAsymmetry::None, false),
        CrossReferenceAsymmetry::State
    );
}

#[test]
fn from_replay_outcome_outranks_state() {
    assert_eq!(
        CrossReferenceAsymmetry::from_replay(true, CrossReferenceAsymmetry::Outcome, false),
        CrossReferenceAsymmetry::Outcome
    );
}

#[test]
fn from_replay_effect_outranks_outcome() {
    assert_eq!(
        CrossReferenceAsymmetry::from_replay(false, CrossReferenceAsymmetry::Outcome, true),
        CrossReferenceAsymmetry::Effect
    );
}

#[test]
fn from_replay_fault_outranks_state_and_effect() {
    assert_eq!(
        CrossReferenceAsymmetry::from_replay(true, CrossReferenceAsymmetry::Fault, true),
        CrossReferenceAsymmetry::Fault
    );
}

#[test]
fn fault_dominated_equal_faulting_outcomes_are_none() {
    assert_eq!(
        CrossReferenceAsymmetry::fault_dominated(Some(&7), Some(&7), always),
        CrossReferenceAsymmetry::None
    );
    assert_eq!(
        CrossReferenceAsymmetry::fault_dominated(None, None, always),
        CrossReferenceAsymmetry::None
    );
}

#[test]
fn fault_dominated_fault_on_either_side_is_fault() {
    let faults_on_two = |value: &u32| *value == 2;
    assert_eq!(
        CrossReferenceAsymmetry::fault_dominated(Some(&1), Some(&2), faults_on_two),
        CrossReferenceAsymmetry::Fault
    );
    assert_eq!(
        CrossReferenceAsymmetry::fault_dominated(Some(&2), Some(&1), faults_on_two),
        CrossReferenceAsymmetry::Fault
    );
    assert_eq!(
        CrossReferenceAsymmetry::fault_dominated(Some(&2), None, faults_on_two),
        CrossReferenceAsymmetry::Fault
    );
}

#[test]
fn fault_dominated_difference_without_fault_is_outcome() {
    assert_eq!(
        CrossReferenceAsymmetry::fault_dominated(Some(&1), Some(&2), never),
        CrossReferenceAsymmetry::Outcome
    );
    assert_eq!(
        CrossReferenceAsymmetry::fault_dominated(None, Some(&2), never),
        CrossReferenceAsymmetry::Outcome
    );
}

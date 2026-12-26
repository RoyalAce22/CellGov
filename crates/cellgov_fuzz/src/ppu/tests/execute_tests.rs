use std::collections::BTreeSet;

use super::*;
use cellgov_ppu::instruction::fuzz::PpuFuzzKind;
use cellgov_ppu::instruction::PpuInstructionKind;

use crate::case::{CaseEligibility, EligibilityReason};
use crate::ppu::generate::{DATA_BASE, DATA_LEN};

fn mftb(rt: u32) -> u32 {
    (31 << 26) | (rt << 21) | (12 << 16) | (8 << 11) | (371 << 1)
}

fn observed_step(verdict: ExecuteVerdict) -> ObservedStep {
    let state = PpuState::new();
    let observation = finish_observation(PpuObservationInput {
        initial_state: &state,
        final_state: &state,
        memory_base: DATA_REGION_BASE,
        initial_memory: &[0; DATA_LEN],
        outcome: PpuObservedOutcome::Execution(verdict.clone()),
        effects: Vec::new(),
        stores: StoreBuffer::new(),
        unit: UNIT,
    })
    .unwrap();
    ObservedStep {
        verdict,
        observation,
    }
}

#[test]
fn a_time_base_read_is_part_of_the_observed_effects() {
    let initial = PpuState::new();
    let instruction = cellgov_ppu::decode::decode(mftb(3)).unwrap();
    let observed = run_once(&instruction, &initial, &[0; DATA_LEN]).unwrap();

    assert!(observed
        .observation
        .committed_effects
        .iter()
        .any(|effect| matches!(effect, Effect::ClockRead { source } if *source == UNIT)));
}

#[test]
fn a_ppu_sequence_retains_terminal_effects() {
    let initial = PpuState::new();
    let run = run_sequence(&[mftb(3)], &initial, &[0; DATA_LEN]).unwrap();

    assert_eq!(run.decoded, 1);
    assert_eq!(run.executed, 1);
    assert!(matches!(
        run.observed.terminal_verdict,
        Some(ExecuteVerdict::Continue)
    ));
    assert!(run
        .observed
        .observation
        .committed_effects
        .iter()
        .any(|effect| matches!(effect, Effect::ClockRead { source } if *source == UNIT)));
}

#[test]
fn a_commit_refusal_is_not_a_successful_fuzz_observation() {
    let state = PpuState::new();
    let mut stores = StoreBuffer::new();
    stores
        .insert(DATA_REGION_BASE - 4, 4, 0x1122_3344)
        .expect("staged");

    let observation = finish_fuzz_observation(PpuObservationInput {
        initial_state: &state,
        final_state: &state,
        memory_base: DATA_REGION_BASE,
        initial_memory: &[0; DATA_LEN],
        outcome: PpuObservedOutcome::Execution(ExecuteVerdict::Continue),
        effects: Vec::new(),
        stores,
        unit: UNIT,
    })
    .unwrap();

    assert!(matches!(
        observation.commit_error,
        Some(PpuObservationError::WriteOutOfRange {
            kind: cellgov_effects::EffectKind::SharedWriteIntent,
            addr,
            len: 4,
        }) if addr == DATA_REGION_BASE - 4
    ));
    assert!(observation.committed_effects.is_empty());
    assert!(matches!(
        observation.staged_effects.as_slice(),
        [Effect::SharedWriteIntent { .. }]
    ));
    let observed = ObservedStep {
        verdict: ExecuteVerdict::Continue,
        observation,
    };
    let assessment = CaseAssessment::new(
        CaseEligibility::Eligible,
        EligibilityReason::InterpreterContract,
        BTreeSet::new(),
    );
    let semantic = ppu_observation(
        [],
        &assessment,
        PpuTerminalObservation::from_step(&observed),
        &observed.observation.committed_effects,
        1,
        ppu_step_changed(&state, &observed),
        CrossReferenceAsymmetry::None,
    );
    assert_eq!(semantic.outcome, Some(OutcomeIdentity::PpuCommitRefusal));
    assert_eq!(
        semantic.state_transition,
        StateTransitionClass::CommitRefused
    );
}

#[test]
fn a_ppu_sequence_fetches_from_the_branch_target() {
    let branch_over_next_word = (18 << 26) | 8;
    let li_r3_one = (14 << 26) | (3 << 21) | 1;
    let nop = 24 << 26;
    let initial = PpuState::new();

    let run = run_sequence(
        &[branch_over_next_word, li_r3_one, nop],
        &initial,
        &[0; DATA_LEN],
    )
    .unwrap();

    assert_eq!(run.decoded, 2);
    assert_eq!(run.executed, 2);
    assert_eq!(run.observed.observation.state.gpr[3], 0);
}

#[test]
fn a_faulting_ppu_sequence_discards_prior_state() {
    const WORD: u16 = 0x1234;
    let li = |rt: u32, value: u16| (14 << 26) | (rt << 21) | u32::from(value);
    let lwz_r4_r5 = (32 << 26) | (4 << 21) | (5 << 16);
    let lmw_r29 = |ra: u32| (46 << 26) | (29 << 21) | (ra << 16);
    let lswi_r29_r30_8 = (31 << 26) | (29 << 21) | (30 << 16) | (8 << 11) | (597 << 1);
    let lswx_r29_r30_r28 = (31 << 26) | (29 << 21) | (30 << 16) | (28 << 11) | (533 << 1);
    let mut initial = PpuState::new();
    initial.set_gpr(30, DATA_BASE);
    initial.set_xer(8);
    let mut memory = [0; DATA_LEN];
    let at = (DATA_BASE - DATA_REGION_BASE) as usize;
    memory[at..at + 4].copy_from_slice(&u32::from(WORD).to_be_bytes());

    // (faulting word, its illegal form or None for a memory fault, r29).
    // [CBE-Handbook p:254 s:9.5.9] With RA in the range, the loads up to the collision complete before the interrupt.
    for (word, illegal, r29) in [
        (lwz_r4_r5, None, 0),
        (lmw_r29(0), Some("lmw"), 0),
        (lmw_r29(30), Some("lmw"), u64::from(WORD)),
        (lswi_r29_r30_8, Some("lswi"), u64::from(WORD)),
        (lswx_r29_r30_r28, Some("lswx"), u64::from(WORD)),
    ] {
        // r29 already holds the word when the load runs.
        let words = [li(3, 1), li(29, WORD), word];
        let run = run_sequence(&words, &initial, &memory).unwrap();

        let label = format!("{word:08x}");
        assert_eq!(run.decoded, 3, "{label}");
        assert_eq!(run.executed, 3, "{label}");
        let mut expected = PpuArchitecturalState::capture(&initial);
        expected.gpr[29] = r29;
        let observation = &run.observed.observation;
        assert_eq!(observation.state, expected, "{label}");
        assert!(observation.committed_effects.is_empty(), "{label}");
        assert!(observation.fault_discarded, "{label}");
        match (illegal, run.observed.terminal_verdict) {
            (None, Some(ExecuteVerdict::MemFault(_))) => {}
            (Some(name), Some(ExecuteVerdict::Fault(fault))) => {
                assert_eq!(fault, cellgov_ppu::exec::PpuFault::illegal(name), "{label}");
            }
            (_, verdict) => panic!("{label}: {verdict:?}"),
        }
    }
}

#[test]
fn fault_discarded_effects_are_not_guest_visible() {
    let lwz_r3_r4 = (32 << 26) | (3 << 21) | (4 << 16);
    let lwz_r5_r6 = (32 << 26) | (5 << 21) | (6 << 16);
    let mut initial = PpuState::new();
    initial.set_gpr(4, DATA_BASE);

    let run = run_sequence(&[lwz_r3_r4, lwz_r5_r6], &initial, &[0; DATA_LEN]).unwrap();

    assert!(!run.observed.observation.staged_effects.is_empty());
    assert!(run.observed.observation.committed_effects.is_empty());
    let assessment = CaseAssessment::new(
        CaseEligibility::Eligible,
        EligibilityReason::InterpreterContract,
        BTreeSet::new(),
    );
    let observation = ppu_observation(
        run.executed_kinds.iter().copied(),
        &assessment,
        PpuTerminalObservation::from_sequence(&run.observed),
        &run.observed.observation.committed_effects,
        run.executed,
        ppu_sequence_changed(&initial, &run.observed),
        CrossReferenceAsymmetry::None,
    );

    assert_eq!(
        observation.state_transition,
        StateTransitionClass::FaultDiscarded
    );
    assert!(observation.effects.is_empty());
}

#[test]
fn replay_requires_the_deterministic_relation() {
    assert!(!requests_replay(&[]));
    assert!(requests_replay(&[PpuMetamorphicRelation::Deterministic]));
}

#[test]
fn ppu_replay_asymmetry_uses_the_strongest_changed_axis() {
    let first = observed_step(ExecuteVerdict::Continue);

    assert_eq!(
        ppu_outcome_asymmetry(PpuOutcomeClass::Continue),
        CrossReferenceAsymmetry::Outcome
    );
    assert_eq!(
        ppu_outcome_asymmetry(PpuOutcomeClass::MemoryFault),
        CrossReferenceAsymmetry::Fault
    );

    let mut second = first.clone();
    second.observation.state.gpr[0] = 1;
    assert_eq!(
        ppu_step_replay_asymmetry(&first, &second),
        CrossReferenceAsymmetry::State
    );

    let mut second = first.clone();
    second.observation.outcome = PpuObservedOutcome::Execution(ExecuteVerdict::Branch);
    assert_eq!(
        ppu_step_replay_asymmetry(&first, &second),
        CrossReferenceAsymmetry::Outcome
    );

    let mut second = first.clone();
    second.observation.outcome =
        PpuObservedOutcome::Execution(ExecuteVerdict::Fault(cellgov_ppu::exec::PpuFault::trap(0)));
    assert_eq!(
        ppu_step_replay_asymmetry(&first, &second),
        CrossReferenceAsymmetry::Fault
    );

    let mut second = first.clone();
    second.verdict = ExecuteVerdict::Branch;
    assert_eq!(
        ppu_step_replay_asymmetry(&first, &second),
        CrossReferenceAsymmetry::Outcome
    );

    let mut second = first.clone();
    second
        .observation
        .committed_effects
        .push(Effect::ClockRead { source: UNIT });
    assert_eq!(
        ppu_step_replay_asymmetry(&first, &second),
        CrossReferenceAsymmetry::Effect
    );

    let mut second = first.clone();
    second.verdict = ExecuteVerdict::Fault(cellgov_ppu::exec::PpuFault::trap(0));
    second
        .observation
        .committed_effects
        .push(Effect::ClockRead { source: UNIT });
    assert_eq!(
        ppu_step_replay_asymmetry(&first, &second),
        CrossReferenceAsymmetry::Fault
    );
}

#[test]
fn ppu_sequence_replay_compares_decoded_and_executed_depth_and_order() {
    let state = PpuState::new();
    let observed = ObservedSequence {
        observation: finish_observation(PpuObservationInput {
            initial_state: &state,
            final_state: &state,
            memory_base: DATA_REGION_BASE,
            initial_memory: &[0; DATA_LEN],
            outcome: PpuObservedOutcome::Execution(ExecuteVerdict::Continue),
            effects: Vec::new(),
            stores: StoreBuffer::new(),
            unit: UNIT,
        })
        .unwrap(),
        terminal_verdict: Some(ExecuteVerdict::Continue),
        decode_refusal: None,
        deterministic: true,
    };
    let ori = InstructionIdentity::Ppu(PpuFuzzKind::Ordinary(PpuInstructionKind::Ori));
    let xori = InstructionIdentity::Ppu(PpuFuzzKind::Ordinary(PpuInstructionKind::Xori));
    let first = ObservedSequenceRun {
        observed,
        decoded: 2,
        decoded_kinds: vec![ori, xori],
        executed: 2,
        executed_kinds: vec![ori, xori],
    };
    let mut decoded_reordered = first.clone();
    decoded_reordered.decoded_kinds.reverse();
    let mut executed_reordered = first.clone();
    executed_reordered.executed_kinds.reverse();
    let mut decoded_deeper = first.clone();
    decoded_deeper.decoded = 3;
    let mut executed_deeper = first.clone();
    executed_deeper.executed = 3;
    let mut refusal = first.clone();
    refusal.observed.decode_refusal = Some((8, u32::MAX));
    let mut outcome = first.clone();
    outcome.observed.observation.outcome = PpuObservedOutcome::NoInstruction;

    assert_eq!(
        ppu_sequence_replay_asymmetry(&first, &decoded_reordered),
        CrossReferenceAsymmetry::State
    );
    assert_eq!(
        ppu_sequence_replay_asymmetry(&first, &executed_reordered),
        CrossReferenceAsymmetry::State
    );
    assert_eq!(
        ppu_sequence_replay_asymmetry(&first, &decoded_deeper),
        CrossReferenceAsymmetry::State
    );
    assert_eq!(
        ppu_sequence_replay_asymmetry(&first, &executed_deeper),
        CrossReferenceAsymmetry::State
    );
    assert_eq!(
        ppu_sequence_replay_asymmetry(&first, &refusal),
        CrossReferenceAsymmetry::Outcome
    );
    assert_eq!(
        ppu_sequence_replay_asymmetry(&first, &outcome),
        CrossReferenceAsymmetry::Outcome
    );
}

#[test]
fn buffer_full_is_decoded_but_not_counted_as_executed() {
    let stw_r3_at_r4 = (36 << 26) | (3 << 21) | (4 << 16);
    let sth_r3_at_r4 = (44 << 26) | (3 << 21) | (4 << 16);
    let mut words = vec![stw_r3_at_r4; 64];
    words.push(sth_r3_at_r4);
    let mut initial = PpuState::new();
    initial.set_gpr(4, DATA_BASE);

    let run = run_sequence(&words, &initial, &[0; DATA_LEN]).unwrap();

    assert_eq!(run.decoded, 65);
    assert_eq!(run.decoded_kinds.len(), 65);
    assert_eq!(run.executed, 64);
    assert_eq!(run.executed_kinds.len(), 64);
    assert_ne!(run.decoded_kinds.last(), run.executed_kinds.last());
    assert!(matches!(
        run.observed.terminal_verdict.as_ref(),
        Some(&ExecuteVerdict::BufferFull)
    ));

    let assessment = CaseAssessment::new(
        CaseEligibility::Eligible,
        EligibilityReason::InterpreterContract,
        BTreeSet::new(),
    );
    let observation = ppu_observation(
        run.executed_kinds.iter().copied(),
        &assessment,
        PpuTerminalObservation::from_sequence(&run.observed),
        &run.observed.observation.committed_effects,
        run.executed,
        ppu_sequence_changed(&initial, &run.observed),
        CrossReferenceAsymmetry::None,
    );
    assert_eq!(observation.sequence_depth, 64);
    assert_eq!(observation.instruction_kinds.len(), 1);
}

#[test]
fn ppu_observation_preserves_the_first_executed_kind() {
    let ori = InstructionIdentity::Ppu(PpuFuzzKind::Ordinary(PpuInstructionKind::Ori));
    let xori = InstructionIdentity::Ppu(PpuFuzzKind::Ordinary(PpuInstructionKind::Xori));
    let assessment = CaseAssessment::new(
        CaseEligibility::Eligible,
        EligibilityReason::InterpreterContract,
        BTreeSet::new(),
    );

    let observation = ppu_observation(
        [xori, ori],
        &assessment,
        PpuTerminalObservation::Execution(Some(&ExecuteVerdict::Continue)),
        &[],
        2,
        false,
        CrossReferenceAsymmetry::None,
    );

    assert_eq!(observation.first_instruction_kind, Some(xori));

    let refusal = ppu_observation(
        [xori, ori],
        &assessment,
        PpuTerminalObservation::DecodeRefusal(Some(&ExecuteVerdict::Continue)),
        &[],
        2,
        false,
        CrossReferenceAsymmetry::None,
    );
    assert_eq!(refusal.outcome, Some(OutcomeIdentity::PpuDecodeRefusal));
    assert_eq!(
        refusal.state_transition,
        StateTransitionClass::FaultDiscarded
    );
}

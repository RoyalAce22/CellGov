//! Offline replay of an SPU reference and the comparison against the observed state.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_event::UnitId;
use cellgov_spu::exec::{execute, SpuStepOutcome};
use cellgov_spu::state::{SpuObservableSnapshot, SPU_REG_COUNT};

use crate::reference::{compare_field, ReferenceComparison, ReferenceField, ReferenceOmission};

use super::validate::{parse_fpscr, parse_index, parse_register};

use super::types::{
    SpuReferenceArtifact, SpuReferenceChannels, SpuReferenceComparison, SpuReferenceComponent,
    SpuReferenceError, SpuReferenceExpected, SpuReferenceOutcome, SpuReferenceReplay,
};

/// Replays the reference offline.
///
/// Facts: `testing.differential.shared_initial_state`.
///
/// # Errors
///
/// Returns an error if the artifact is invalid or if replay cannot fetch or decode an instruction.
pub fn replay_reference(
    artifact: &SpuReferenceArtifact,
) -> Result<SpuReferenceReplay, SpuReferenceError> {
    artifact.validate()?;
    let mut initial = artifact.initial_state.to_state()?;
    for (index, word) in artifact.words.iter().enumerate() {
        let offset = artifact.initial_state.pc as usize + index * 4;
        initial.ls[offset..offset + 4].copy_from_slice(&word.to_be_bytes());
    }
    let loaded = initial.clone();
    let mut state = initial;
    let mut outcome = SpuStepOutcome::Continue;
    for _ in &artifact.words {
        let pc = state.pc;
        let raw = state.fetch().ok_or(SpuReferenceError::Fetch { pc })?;
        let instruction = cellgov_spu::decode::decode(raw)
            .map_err(|source| SpuReferenceError::Decode { pc, source })?;
        outcome = execute(&instruction, &mut state, UnitId::new(0));
        crate::seeded::spu_observed(
            &instruction,
            cellgov_spu::fuzz::SpuOutcomeClass::from_outcome(&outcome),
            &mut state,
        );
        match outcome {
            SpuStepOutcome::Continue => state.advance_pc(),
            SpuStepOutcome::Branch => {}
            SpuStepOutcome::Yield { .. } | SpuStepOutcome::MemoryRead { .. } => break,
            // [SPU-ISA p:238 s:10. Control Instructions] a stop leaves PC at the next word, masked by LSLR.
            SpuStepOutcome::Stop { kind, signal } => {
                state.record_stop(kind, signal);
                break;
            }
            SpuStepOutcome::Fault(_) => {
                state = loaded.clone();
                break;
            }
        }
    }
    let observed = SpuObservableSnapshot::capture(&state);
    let initial = SpuObservableSnapshot::capture(&loaded);
    let comparison = compare_reference(&artifact.expected, &initial, &observed, &outcome)?;
    Ok(SpuReferenceReplay {
        initial,
        state: observed,
        outcome,
        comparison,
    })
}

/// Compares represented fields against the replay's final state and outcome.
///
/// The comparison starts with `loaded` and applies the reference's expected register and local-store changes.
/// For each field that the reference represents, it compares the whole register bank or local store against `observed`.
///
/// Facts: `testing.seeded.reference`, `testing.differential.machine_state`, `testing.differential.machine_exception`.
///
/// # Errors
///
/// Returns an error in these cases:
///
/// - The expected effects are nonempty.
/// - The expected FPSCR text is invalid.
/// - An expected register or local-store entry is invalid.
pub fn compare_reference(
    expected: &SpuReferenceExpected,
    loaded: &SpuObservableSnapshot,
    observed: &SpuObservableSnapshot,
    outcome: &SpuStepOutcome,
) -> Result<SpuReferenceComparison, SpuReferenceError> {
    if expected
        .effects
        .as_value()
        .is_some_and(|effects| !effects.is_empty())
    {
        return Err(SpuReferenceError::Invalid {
            field: "expected.effects",
        });
    }
    if expected
        .fpscr
        .as_value()
        .is_some_and(|hex| parse_fpscr(hex).is_none())
    {
        return Err(SpuReferenceError::Invalid {
            field: "expected.fpscr",
        });
    }
    let mut comparison = SpuReferenceComparison {
        compared: BTreeSet::new(),
        differences: BTreeSet::new(),
        unrepresented: BTreeMap::new(),
    };
    let mut registers = loaded.regs;
    if let ReferenceField::Value { value } = &expected.regs_hex {
        for (index, hex) in value {
            let index = parse_index(index, SPU_REG_COUNT).ok_or(SpuReferenceError::Invalid {
                field: "expected.regs_hex",
            })?;
            registers[index] = parse_register(hex).ok_or(SpuReferenceError::Invalid {
                field: "expected.regs_hex",
            })?;
        }
    }
    compare_field(
        &mut comparison,
        SpuReferenceComponent::Registers,
        &expected.regs_hex,
        |_| (registers != observed.regs).then_some(()),
    );
    let mut ls = loaded.ls.clone();
    if let ReferenceField::Value { value } = &expected.local_store {
        for (offset, &byte) in value {
            let offset = parse_index(offset, ls.len()).ok_or(SpuReferenceError::Invalid {
                field: "expected.local_store",
            })?;
            ls[offset] = byte;
        }
    }
    compare_field(
        &mut comparison,
        SpuReferenceComponent::LocalStore,
        &expected.local_store,
        |_| (ls != observed.ls).then_some(()),
    );
    compare_field(
        &mut comparison,
        SpuReferenceComponent::ProgramCounter,
        &expected.pc,
        |value| (*value != observed.pc).then_some(()),
    );
    compare_field(
        &mut comparison,
        SpuReferenceComponent::Channels,
        &expected.channels,
        |value| (*value != SpuReferenceChannels::from(&observed.channels)).then_some(()),
    );
    compare_field(
        &mut comparison,
        SpuReferenceComponent::Reservation,
        &expected.reservation,
        |value| (*value != observed.reservation.map(|line| line.addr())).then_some(()),
    );
    compare_field(
        &mut comparison,
        SpuReferenceComponent::Outcome,
        &expected.outcome,
        |value| (*value != SpuReferenceOutcome::from(outcome)).then_some(()),
    );
    let effects_empty = match outcome {
        SpuStepOutcome::Yield { effects, .. } => effects.is_empty(),
        SpuStepOutcome::Continue
        | SpuStepOutcome::Branch
        | SpuStepOutcome::MemoryRead { .. }
        | SpuStepOutcome::Fault(_)
        | SpuStepOutcome::Stop { .. } => true,
    };
    compare_field(
        &mut comparison,
        SpuReferenceComponent::Effects,
        &expected.effects,
        |_| (!effects_empty).then_some(()),
    );
    compare_field(
        &mut comparison,
        SpuReferenceComponent::FaultDiscard,
        &expected.fault_discarded,
        |value| (*value != matches!(outcome, SpuStepOutcome::Fault(_))).then_some(()),
    );
    compare_field(
        &mut comparison,
        SpuReferenceComponent::Fpscr,
        &expected.fpscr,
        |value| (parse_fpscr(value) != Some(observed.fpscr)).then_some(()),
    );
    Ok(comparison)
}

impl ReferenceComparison for SpuReferenceComparison {
    type Component = SpuReferenceComponent;
    type Difference = ();

    fn compared(&mut self, component: SpuReferenceComponent) {
        self.compared.insert(component);
    }

    fn differs(&mut self, component: SpuReferenceComponent, _difference: ()) {
        self.differences.insert(component);
    }

    fn omitted(
        &mut self,
        component: SpuReferenceComponent,
        omission: ReferenceOmission,
        _reason: &str,
    ) {
        self.unrepresented.insert(component, omission);
    }
}

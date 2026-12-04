//! The fingerprint an SPU engine records for a write outside the allowed
//! footprint.

use cellgov_spu::observation::SpuObservationComponent;

use super::sequence_relations::divergence_class;
use crate::report::{
    CheckIdentity, ComponentIdentity, FuzzTarget, InstructionIdentity, OutcomeIdentity,
    SemanticFingerprint,
};

/// The identity of a write outside the allowed footprint, in `component`;
/// see [`ComponentIdentity`] for why the component is part of it.
pub(super) fn footprint_fingerprint(
    target: FuzzTarget,
    instruction_kind: Option<InstructionIdentity>,
    component: SpuObservationComponent,
    outcome: Option<OutcomeIdentity>,
) -> SemanticFingerprint {
    SemanticFingerprint {
        target,
        instruction_kind,
        check: CheckIdentity::AllowedFootprint,
        divergence: divergence_class(component),
        outcome,
        effect: None,
        component: Some(ComponentIdentity::Spu(component)),
    }
}

#[cfg(test)]
#[path = "tests/record_tests.rs"]
mod tests;

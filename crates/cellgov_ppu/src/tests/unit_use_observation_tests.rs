//! The unit-use bits are architectural state: two observations that
//! differ only in them differ outside every permitted delta.

use super::*;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_FP, MSR_VXU};

const DELTAS: [PpuPermittedDelta; 4] = [
    PpuPermittedDelta::Cr0,
    PpuPermittedDelta::Cr1,
    PpuPermittedDelta::Cr6,
    PpuPermittedDelta::XerOverflow,
];

/// The observation of a thread with the unit-use bits `bits` that runs
/// no instruction.
fn observation_with(bits: u64) -> PpuObservation {
    let mut state = PpuState::new();
    state.set_units_used(bits);
    finish_observation(PpuObservationInput {
        initial_state: &state,
        final_state: &state,
        memory_base: 0,
        initial_memory: &[0; 16],
        outcome: PpuObservedOutcome::Execution(ExecuteVerdict::Continue),
        effects: Vec::new(),
        stores: StoreBuffer::new(),
        unit: UnitId::new(0),
    })
    .unwrap()
}

#[test]
fn the_observation_records_the_unit_use_bits() {
    assert_eq!(
        observation_with(MSR_FP | MSR_VXU).state.units_used,
        MSR_FP | MSR_VXU
    );
    assert_eq!(observation_with(0).state.units_used, 0);
}

#[test]
fn a_difference_in_the_unit_use_bits_is_outside_every_permitted_delta() {
    let used = observation_with(MSR_FP);
    let unused = observation_with(0);
    for (i, delta) in DELTAS.into_iter().enumerate() {
        assert_eq!(
            unused
                .compare_metamorphic(&used, delta)
                .disallowed_differences,
            [PpuObservationComponent::State].into_iter().collect(),
            "delta {i}"
        );
    }
}

//! The unit-use bits of a thread with no supervisor registers: they
//! reach the state hash through the supervisor lane.

use crate::state::PpuState;
use crate::supervisor::SupervisorState;
use std::collections::BTreeSet;
#[test]
fn the_unit_use_bits_of_a_title_thread_reach_the_hash_through_the_supervisor_lane() {
    use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_FP, MSR_VXU};
    let fresh = PpuState::new();
    let mut s = PpuState::new();
    let mut hashes = BTreeSet::new();
    for bits in [0, MSR_FP, MSR_VXU, MSR_FP | MSR_VXU] {
        s.set_units_used(bits | MSR_PR_ONLY);
        assert!(s.hash_is_current(), "bits {bits:#x}");
        assert_eq!(s.units_used(), bits, "only FP and VXU are kept");
        assert_eq!(s.fingerprint().supervisor, bits);
        hashes.insert(s.state_hash());
    }
    assert_eq!(hashes.len(), 4, "each unit-use value hashes apart");
    s.set_units_used(0);
    assert_eq!(s.state_hash(), fresh.state_hash());
}

#[test]
fn a_thread_with_supervisor_registers_hashes_their_digest_and_not_the_unit_use_bits() {
    use cellgov_ps3_abi::hw::ppu_supervisor::MSR_FP;
    let mut s = PpuState::new();
    s.set_supervisor(Some(SupervisorState::new(0)));
    let before = s.state_hash();
    s.set_units_used(MSR_FP);
    assert!(s.hash_is_current());
    assert_eq!(s.state_hash(), before);
}

#[test]
fn a_clone_keeps_the_unit_use_bits_and_their_hash() {
    use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_FP, MSR_VXU};
    let mut s = PpuState::new();
    s.set_units_used(MSR_FP | MSR_VXU);
    let copy = s.clone();
    assert_eq!(copy.units_used(), MSR_FP | MSR_VXU);
    assert!(copy.hash_is_current());
    assert_eq!(copy.state_hash(), s.state_hash());
    assert_ne!(copy.state_hash(), PpuState::new().state_hash());
}

/// An MSR bit outside FP and VXU, which the unit-use bits drop.
const MSR_PR_ONLY: u64 = cellgov_ps3_abi::hw::ppu_supervisor::MSR_PR;

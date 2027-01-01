//! Every SPU fault class has a reader's name, and a gap unless the guest
//! caused the fault.

use cellgov_effects::FaultKind;

use super::{describe_guest_fault, fault_gap, EVERY_FAULT_CLASS, FAULT_LS_OUT_OF_RANGE};

#[test]
fn every_raised_class_is_named_and_no_other_is() {
    for class in EVERY_FAULT_CLASS {
        assert!(
            describe_guest_fault(class).is_some(),
            "0x{class:08x} has no name"
        );
        // An access outside the local store is the only fault of the guest.
        let gap = fault_gap(FaultKind::Guest(class));
        assert_eq!(gap.is_some(), class != FAULT_LS_OUT_OF_RANGE, "{class:#x}");
    }
    assert_eq!(describe_guest_fault(0x0012_0000), None);
    assert_eq!(describe_guest_fault(0x0105_0000), None);
}

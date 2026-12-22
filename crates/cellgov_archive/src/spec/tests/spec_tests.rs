use super::*;
use crate::FirmwareRole;

#[test]
fn the_firmware_role_labels_are_the_code_labels_in_order() {
    // The null cell means no role, so it is not an enum label.
    let roles: Vec<&str> = FirmwareRole::ALL
        .iter()
        .filter(|r| **r != FirmwareRole::None)
        .map(|r| r.label())
        .collect();
    assert_eq!(roles, FIRMWARE_ROLES);
    assert_eq!(FirmwareRole::None.label(), crate::NONE);
}

#[test]
fn every_class_has_a_distinct_label() {
    let labels: Vec<&str> = OwnerClass::ALL.iter().map(|c| c.label()).collect();
    assert_eq!(labels, ["extracted", "generated", "curated", "attributed"]);
}

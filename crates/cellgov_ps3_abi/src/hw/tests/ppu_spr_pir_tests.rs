//! The PIR reads as a privileged SPR and writes as a hypervisor one.

use super::*;

/// The PIR's SPR number.
const PIR: u16 = 1023;

/// [PPC-Book3 p:17 s:3.3.6] Read access to the PIR is privileged.
/// [PPC-Book3 p:7 s:1.7.5] The PIR is a hypervisor resource, which only hypervisor state can modify.
#[test]
fn the_pir_reads_as_privileged_and_writes_as_hypervisor() {
    assert_eq!(spr_row(PIR).map(|r| r.name), Some("PIR"));
    assert_eq!(
        (spr_read_class(PIR), spr_write_class(PIR)),
        (SprClass::Privileged, SprClass::Hypervisor)
    );
}

use super::super::device_register::DEVICE_REGISTER_READS;
use super::*;

/// The offset of HCSPARAMS in a controller's MMIO region.
///
/// [EHCI p:13 s:2.2] HCSPARAMS is at offset 04h of the capability registers.
const HCSPARAMS: u64 = 4;

#[test]
fn portsc_sits_at_44h_and_each_bit_is_at_the_position_the_register_description_gives() {
    // [EHCI p:26 s:2.3.9] PORTSC is at operational base + 44h.
    assert_eq!(PORTSC, 0x44);
    // (mask, bit position) of Current Connect Status, Port Enabled,
    // Over-current Active, Suspend, Port Reset, Port Power and Port Owner.
    // [EHCI p:30 s:2.3.9] Bit 0. [EHCI p:29 s:2.3.9] Bits 2 and 4.
    // [EHCI p:28 s:2.3.9] Bits 7 and 8. [EHCI p:27 s:2.3.9] Bits 12 and 13.
    let bits = [
        (PORTSC_CCS, 0),
        (PORTSC_PED, 2),
        (PORTSC_OCA, 4),
        (PORTSC_SUSPEND, 7),
        (PORTSC_PR, 8),
        (PORTSC_PP, 12),
        (PORTSC_PO, 13),
    ];
    assert_eq!(bits.len(), 7);
    for (mask, bit) in bits {
        assert_eq!(mask, 1u32 << bit, "bit {bit}");
    }
    // [EHCI p:28 s:2.3.9] Line Status is bits 11:10.
    assert_eq!(PORTSC_LINE_STATUS, 0b11 << 10);
    // [EHCI p:26 s:2.3.9] The default is 00002000h with Port Power 0.
    assert_eq!(PORTSC_RESET_VALUE, 0x0000_2000);
}

#[test]
fn the_kernels_port_status_load_keeps_the_six_status_bits() {
    assert_eq!(EHCI_PORT_READERS.len(), 1);
    let read = EHCI_PORT_READERS[0];
    assert_eq!(read.firmware, "4.93");
    // CCS (bit 0), PED (2), OCA (4), Suspend (7), Port Reset (8), Port
    // Power (12), from [OFW-4.93 lv2_kernel a:0x80000000002438C4-0x8000000000243A64].
    assert_eq!(read.kept, 0x1195);
}

#[test]
fn the_port_count_is_the_captured_n_ports_of_each_controller() {
    let mut checked = 0;
    for c in EHCI_CONTROLLERS {
        let row = DEVICE_REGISTER_READS
            .iter()
            .find(|r| {
                (r.firmware, r.bus, r.device, r.offset) == (c.firmware, c.bus, c.device, HCSPARAMS)
            })
            .expect("a HCSPARAMS row");
        assert_eq!(row.known & 0xF, 0xF, "{c:?}");
        assert_eq!(
            usize::try_from(row.value & 0xF).unwrap(),
            EHCI_PORTS,
            "{c:?}"
        );
        checked += 1;
    }
    assert_eq!(checked, EHCI_CONTROLLERS.len());
    assert!(checked > 0);
}

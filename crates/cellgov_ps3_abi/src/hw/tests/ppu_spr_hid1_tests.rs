use super::*;

/// [CBE-Handbook p:789 s:C.2.1] HID1 is SPR 1009.
/// [PPC-Book3 p:7 s:1.7.5] The HID registers are hypervisor resources.
#[test]
fn hid1_is_spr_1009_of_the_hypervisor_class_both_ways() {
    assert_eq!(
        spr_row(1009),
        Some(&SprRow {
            spr: 1009,
            name: "HID1",
            read: SprClass::Hypervisor,
            write: SprClass::Hypervisor,
        })
    );
}

/// [CBE-Handbook p:789 s:C.2.1] The PPU signal-selection tables give an SPR number only for HID1.
#[test]
fn the_spr_numbers_beside_hid1_stay_reserved() {
    for spr in [1008, 1010, 1011, 1012] {
        assert_eq!(spr_row(spr), None, "{spr}");
    }
}

use super::*;

#[test]
fn each_status_bit_is_at_the_bit_of_its_source_enable() {
    assert_eq!(HC_INTERRUPT_STATUS_DEFINED, HC_INTERRUPT_SOURCES);
    assert_eq!(HC_INTERRUPT_STATUS_DEFINED & HC_INTERRUPT_MIE, 0);
}

#[test]
fn the_handler_has_one_distinct_status_store_for_each_status_bit() {
    assert_eq!(
        OHCI_STATUS_STORES.len(),
        HC_INTERRUPT_STATUS_DEFINED.count_ones() as usize
    );
    let mut stores: Vec<u64> = OHCI_STATUS_STORES.iter().map(|s| s.store).collect();
    stores.sort_unstable();
    stores.dedup();
    assert_eq!(stores.len(), OHCI_STATUS_STORES.len());
    for s in OHCI_STATUS_STORES {
        assert_eq!(
            (s.firmware, s.register),
            ("4.93", HC_INTERRUPT_STATUS),
            "{s:?}"
        );
        assert!(
            (0x8000_0000_0024_F62C..0x8000_0000_0024_F900).contains(&s.store),
            "{s:?}"
        );
    }
}

/// [OHCI p:114 s:7.1.4] Figure 7-4 puts SO in bit 0, WDH in bit 1, SF in
/// bit 2, RD in bit 3, UE in bit 4, FNO in bit 5, RHSC in bit 6 and OC in
/// bit 30.
#[test]
fn each_status_bit_constant_is_at_its_position_in_figure_7_4() {
    assert_eq!(
        [
            HC_INTERRUPT_SO,
            HC_INTERRUPT_WDH,
            HC_INTERRUPT_SF,
            HC_INTERRUPT_RD,
            HC_INTERRUPT_UE,
            HC_INTERRUPT_FNO,
            HC_INTERRUPT_RHSC,
            HC_INTERRUPT_OC,
        ],
        [0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40, 0x4000_0000]
    );
}

/// Each store is the `stw r0,12(rN)` of the kernel's interrupt handler
/// that clears one status bit, in the order of the addresses:
/// SF, OC, FNO, RD, SO, RHSC, UE and WDH. The disassembly of
/// [OFW-4.93 lv2_kernel a:0x800000000024F62C] gives each address.
#[test]
fn the_status_stores_are_the_eight_handler_stores_at_their_disassembled_addresses() {
    let mut stores: Vec<u64> = OHCI_STATUS_STORES.iter().map(|s| s.store).collect();
    stores.sort_unstable();
    assert_eq!(
        stores,
        [
            0x8000_0000_0024_F6DC,
            0x8000_0000_0024_F7E0,
            0x8000_0000_0024_F7F8,
            0x8000_0000_0024_F81C,
            0x8000_0000_0024_F838,
            0x8000_0000_0024_F864,
            0x8000_0000_0024_F890,
            0x8000_0000_0024_F8D4,
        ]
    );
}

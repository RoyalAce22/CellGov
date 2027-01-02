//! The store of SF to HcInterruptDisable by the SF branch of the kernel's
//! interrupt handler of a declared companion controller at 4.93.

use cellgov_ps3_abi::hw::ohci::{
    HC_INTERRUPT_DISABLE, HC_INTERRUPT_ENABLE, HC_INTERRUPT_SF, HC_INTERRUPT_SOURCES,
    OHCI_ENABLED_SOURCES, OHCI_RECLAIM_ENABLE_STORES,
};

use super::ohci_declare_tests::step;
use super::ohci_start_memory_tests::started;

/// Address of the store that disables SF [OFW-4.93 lv2_kernel a:0x800000000024F9E0-0x800000000024F9E4].
///
/// Facts: `lv2.ohci.sf.register_base`, `lv2.ohci.sf.empty_list`.
const SF_DISABLE: u64 = 0x8000_0000_0024_F9E4;

#[test]
fn the_handler_s_sf_disable_store_is_taken_and_makes_sf_enable_a_known_zero() {
    let (mut mem, base) = started();
    let (enable, disable) = (base + HC_INTERRUPT_ENABLE, base + HC_INTERRUPT_DISABLE);
    let reclaim = OHCI_RECLAIM_ENABLE_STORES[0].store;
    assert!(step(&mut mem, enable, HC_INTERRUPT_SF, reclaim));
    let enables = mem.register_word(enable).unwrap();
    assert_eq!(
        enables.value & HC_INTERRUPT_SOURCES,
        OHCI_ENABLED_SOURCES | HC_INTERRUPT_SF
    );
    // HcInterruptDisable has no declared writer, so the memory accepts this store.
    assert!(step(&mut mem, disable, HC_INTERRUPT_SF, SF_DISABLE));
    let enables = mem.register_word(enable).unwrap();
    assert_eq!(enables.known & HC_INTERRUPT_SOURCES, HC_INTERRUPT_SOURCES);
    assert_eq!(enables.value & HC_INTERRUPT_SOURCES, OHCI_ENABLED_SOURCES);
    // [OHCI p:116 s:7.1.6] A read of HcInterruptDisable returns HcInterruptEnable.
    assert_eq!(mem.register_word(disable), Some(enables));
}

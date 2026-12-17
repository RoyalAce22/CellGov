//! The store of SF to HcInterruptDisable by the SF branch of the kernel's
//! interrupt handler of a declared companion controller at 4.93.

use cellgov_ps3_abi::hw::ohci::{
    HC_INTERRUPT_DISABLE, HC_INTERRUPT_ENABLE, HC_INTERRUPT_SF, HC_INTERRUPT_SOURCES,
    OHCI_ENABLED_SOURCES, OHCI_ENABLE_STORES,
};

use super::ohci_declare_tests::step;
use super::ohci_start_memory_tests::started;

/// [OFW-4.93 lv2_kernel a:0x800000000024F9E0-0x800000000024F9E4] li r0,4;
/// stw r0,20(r9), with r9 from the ld at
/// [OFW-4.93 lv2_kernel a:0x800000000024F6C4]. The branch at
/// [OFW-4.93 lv2_kernel a:0x800000000024F6E4] enters it when the list head
/// at offset 208 of the controller's record is null.
const SF_DISABLE: u64 = 0x8000_0000_0024_F9E4;

/// HcInterruptDisable has no declared writer, so the memory takes the
/// handler's store. The setup's enable store sets SF enable here in place
/// of the endpoint-link store, which is no declared writer of
/// HcInterruptEnable.
#[test]
fn the_handler_s_sf_disable_store_is_taken_and_makes_sf_enable_a_known_zero() {
    let (mut mem, base) = started();
    let (enable, disable) = (base + HC_INTERRUPT_ENABLE, base + HC_INTERRUPT_DISABLE);
    let setup = OHCI_ENABLE_STORES[0].store;
    assert!(step(&mut mem, enable, HC_INTERRUPT_SF, setup));
    let enables = mem.register_word(enable).unwrap();
    assert_eq!(
        enables.value & HC_INTERRUPT_SOURCES,
        OHCI_ENABLED_SOURCES | HC_INTERRUPT_SF
    );
    assert!(step(&mut mem, disable, HC_INTERRUPT_SF, SF_DISABLE));
    let enables = mem.register_word(enable).unwrap();
    assert_eq!(enables.known & HC_INTERRUPT_SOURCES, HC_INTERRUPT_SOURCES);
    assert_eq!(enables.value & HC_INTERRUPT_SOURCES, OHCI_ENABLED_SOURCES);
    // [OHCI p:116 s:7.1.6] A read of HcInterruptDisable returns HcInterruptEnable.
    assert_eq!(mem.register_word(disable), Some(enables));
}

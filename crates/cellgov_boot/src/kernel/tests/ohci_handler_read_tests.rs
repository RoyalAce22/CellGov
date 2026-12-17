//! The loads of HcInterruptStatus and HcInterruptEnable by the kernel's
//! interrupt handler of a declared companion controller at 4.93.

use cellgov_ps3_abi::hw::ohci::{
    HC_INTERRUPT_ENABLE, HC_INTERRUPT_FNO, HC_INTERRUPT_SF, HC_INTERRUPT_SOURCES,
    HC_INTERRUPT_STATUS, OHCI_ENABLED_SOURCES, OHCI_ENABLE_STORES,
};

use super::ohci_declare_tests::{bases, declared};
use super::ohci_start_memory_tests::started;

/// [OFW-4.93 lv2_kernel a:0x800000000024F694] lwz r11,12(r10).
const STATUS_READ: u64 = 0x8000_0000_0024_F694;
/// [OFW-4.93 lv2_kernel a:0x800000000024F698] lwz r0,16(r10).
const ENABLE_READ: u64 = 0x8000_0000_0024_F698;
/// [OFW-4.93 lv2_kernel a:0x800000000024F15C] stw r0,16(r10), with r0 = 4
/// (SF) from the li at +0x150: a kernel store to HcInterruptEnable that
/// is no declared writer.
const UNLINK_ENABLE: u64 = 0x8000_0000_0024_F15C;

#[test]
fn a_started_controller_answers_both_handler_loads_while_sf_and_fno_are_unknown() {
    let (mem, base) = started();
    let status = base + HC_INTERRUPT_STATUS;
    let enable = base + HC_INTERRUPT_ENABLE;
    let frame = HC_INTERRUPT_SF | HC_INTERRUPT_FNO;
    assert_eq!(mem.register_word(status).unwrap().known & frame, 0);
    assert_eq!(
        mem.register_read(status, STATUS_READ).map(|r| r.0),
        Some(status)
    );
    assert_eq!(
        mem.register_read(enable, ENABLE_READ).map(|r| r.0),
        Some(enable)
    );
    // Each source that the status load drops has a known 0 enable bit.
    let enables = mem.register_word(enable).unwrap();
    assert_eq!(enables.known & HC_INTERRUPT_SOURCES, HC_INTERRUPT_SOURCES);
    assert_eq!(enables.value & HC_INTERRUPT_SOURCES, OHCI_ENABLED_SOURCES);
}

#[test]
fn a_controller_before_the_halt_answers_neither_handler_load() {
    let mem = declared();
    let bases = bases();
    assert_eq!(bases.len(), 2);
    for base in bases {
        let status = base + HC_INTERRUPT_STATUS;
        let enable = base + HC_INTERRUPT_ENABLE;
        assert_eq!(mem.register_read(status, STATUS_READ), None, "{base:x}");
        assert_eq!(mem.register_read(enable, ENABLE_READ), None, "{base:x}");
    }
}

#[test]
fn only_the_setup_enable_store_can_set_an_enable_bit() {
    let (mem, base) = started();
    let enable = base + HC_INTERRUPT_ENABLE;
    assert_eq!(OHCI_ENABLE_STORES.len(), 1);
    let setup = OHCI_ENABLE_STORES[0].store;
    for bit in [HC_INTERRUPT_SF, HC_INTERRUPT_FNO] {
        assert!(mem.register_store_accepted(enable, bit, setup), "{bit:#x}");
        assert!(
            !mem.register_store_accepted(enable, bit, UNLINK_ENABLE),
            "{bit:#x}"
        );
    }
}

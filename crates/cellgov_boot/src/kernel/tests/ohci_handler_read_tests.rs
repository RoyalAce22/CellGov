//! The loads of HcInterruptStatus and HcInterruptEnable by the kernel's
//! interrupt handler of a declared companion controller at 4.93.

use cellgov_ps3_abi::hw::ohci::{
    HC_INTERRUPT_DISABLE, HC_INTERRUPT_ENABLE, HC_INTERRUPT_FNO, HC_INTERRUPT_SF,
    HC_INTERRUPT_SOURCES, HC_INTERRUPT_STATUS, OHCI_ENABLED_SOURCES, OHCI_ENABLE_STORES,
    OHCI_FRAME_STORES, OHCI_HALT_STORES, OHCI_POINTER_STORES, OHCI_RECLAIM_ENABLE_STORES,
    OHCI_ROOT_HUB_STORES, OHCI_START_STORES, OHCI_STATUS_STORES,
};

use super::ohci_declare_tests::{bases, declared, step};
use super::ohci_start_memory_tests::started;

/// [OFW-4.93 lv2_kernel a:0x800000000024F694] lwz r11,12(r10).
const STATUS_READ: u64 = 0x8000_0000_0024_F694;
/// [OFW-4.93 lv2_kernel a:0x800000000024F698] lwz r0,16(r10).
const ENABLE_READ: u64 = 0x8000_0000_0024_F698;
/// [OFW-4.93 lv2_kernel a:0x800000000024F15C] stw r0,16(r10), with r0 = 4
/// (SF) from the li at +0x150.
const RECLAIM_ENABLE: u64 = 0x8000_0000_0024_F15C;
/// [OFW-4.93 lv2_kernel a:0x800000000024F9E4] stw r0,20(r9), with r0 = 4
/// (SF) from the li at +0x9E0.
const SF_DISABLE: u64 = 0x8000_0000_0024_F9E4;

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

/// Once the reclaim store sets SF enable, the status load waits for a known
/// SF bit. The handler's SF disable store makes SF enable a known 0 again,
/// and the status load is then answered with SF unknown.
#[test]
fn the_status_load_keeps_sf_only_while_sf_enable_is_not_a_known_zero() {
    let (mut mem, base) = started();
    let (status, enable) = (base + HC_INTERRUPT_STATUS, base + HC_INTERRUPT_ENABLE);
    assert_eq!(OHCI_RECLAIM_ENABLE_STORES.len(), 1);
    assert_eq!(OHCI_RECLAIM_ENABLE_STORES[0].store, RECLAIM_ENABLE);
    assert!(step(&mut mem, enable, HC_INTERRUPT_SF, RECLAIM_ENABLE));
    let enables = mem.register_word(enable).unwrap();
    assert_eq!(
        enables.value & HC_INTERRUPT_SOURCES,
        OHCI_ENABLED_SOURCES | HC_INTERRUPT_SF
    );
    assert_eq!(
        mem.register_word(status).unwrap().known & HC_INTERRUPT_SF,
        0
    );
    assert_eq!(mem.register_read(status, STATUS_READ), None);
    assert_eq!(
        mem.register_read(enable, ENABLE_READ).map(|r| r.0),
        Some(enable)
    );
    let disable = base + HC_INTERRUPT_DISABLE;
    assert!(step(&mut mem, disable, HC_INTERRUPT_SF, SF_DISABLE));
    assert_eq!(
        mem.register_word(status).unwrap().known & HC_INTERRUPT_SF,
        0
    );
    assert_eq!(
        mem.register_read(status, STATUS_READ).map(|r| r.0),
        Some(status)
    );
}

/// The store of each row, in every table that the declaration takes as
/// writers or overwriters, that names HcInterruptEnable at 4.93.
fn enable_writers() -> Vec<u64> {
    let mut stores: Vec<u64> = OHCI_HALT_STORES
        .iter()
        .chain(OHCI_POINTER_STORES)
        .chain(OHCI_ROOT_HUB_STORES)
        .chain(OHCI_FRAME_STORES)
        .chain(OHCI_STATUS_STORES)
        .chain(OHCI_ENABLE_STORES)
        .chain(OHCI_RECLAIM_ENABLE_STORES)
        .chain(OHCI_START_STORES)
        .filter(|s| s.firmware == "4.93" && s.register == HC_INTERRUPT_ENABLE)
        .map(|s| s.store)
        .collect();
    stores.sort_unstable();
    stores
}

#[test]
fn only_the_setup_and_reclaim_stores_can_set_an_enable_bit() {
    let (mem, base) = started();
    let enable = base + HC_INTERRUPT_ENABLE;
    let setup = OHCI_ENABLE_STORES[0].store;
    let writers = enable_writers();
    assert_eq!(writers, [setup, RECLAIM_ENABLE]);
    let mut probes = vec![0, setup + 4, RECLAIM_ENABLE - 4];
    probes.extend(writers.iter().flat_map(|&w| [w - 4, w, w + 4]));
    for store in probes {
        for bit in [HC_INTERRUPT_SF, HC_INTERRUPT_FNO] {
            assert_eq!(
                mem.register_store_accepted(enable, bit, store),
                writers.contains(&store),
                "{store:x} {bit:#x}"
            );
        }
    }
}

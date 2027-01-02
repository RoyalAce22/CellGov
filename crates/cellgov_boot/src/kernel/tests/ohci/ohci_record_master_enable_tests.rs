//! The expiry of a companion controller's walk record against
//! MasterInterruptEnable: a forgotten walk settles while MIE is a known 0,
//! whatever the enable bits of the walked sources hold. A forgotten walk
//! also settles while each walked enable bit is a known 0.
//!
//! [OHCI p:113 s:7.1.4] A set status bit generates an interrupt when its enable bit and MIE are set.

use cellgov_mem::{ByteRange, GuestAddr, Line, RegisterChange, RegisterStore, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{HCFS_USB_RESET, HC_CONTROL_HCFS, HC_INTERRUPT_MIE};

use super::super::{request, store_enable, CONTROL, ENABLE, INITIAL, STATUS};
use super::*;

/// The word of the kernel's enable store: MIE, RHSC, UE, WDH and SO
/// [OFW-4.93 lv2_kernel a:0x800000000024ECAC-0x800000000024ECB8].
const KERNEL_ENABLE: u32 = 0x8000_0053;

/// The real address of the recorded interrupt table: 32 entries of 4 bytes.
const TABLE: u64 = 0x1000;

/// The declared words with `enable` in HcInterruptEnable, a known 0
/// HcInterruptStatus, a known USBRESET functional state, and the interrupt
/// table in the walk record.
fn recorded_words(enable: RegisterWord) -> [RegisterWord; WORDS] {
    let mut words = INITIAL;
    words[CONTROL] = RegisterWord {
        value: HCFS_USB_RESET,
        known: HC_CONTROL_HCFS,
    };
    words[ENABLE] = enable;
    words[STATUS] = RegisterWord::known(0);
    assert!(record_walk(
        &mut words,
        &(0..32).map(|i| TABLE + 4 * i).collect()
    ));
    assert!(holds_walk(&words));
    words
}

/// The expiry of the controller of bus 1 device 1 for a write of the first
/// recorded word.
fn expire_table_write(words: &mut [RegisterWord; WORDS]) -> bool {
    let written = [ByteRange::new(GuestAddr::new(TABLE), 4).unwrap()];
    let change = RegisterChange {
        ended: &[1],
        written: &written,
        remapped: &[],
    };
    expire_walk::<0>(words, &change)
}

#[test]
fn a_forgotten_walk_settles_while_master_interrupt_enable_is_a_known_0() {
    let cases = [
        RegisterWord::known(KERNEL_ENABLE & !HC_INTERRUPT_MIE),
        RegisterWord {
            value: 0,
            known: HC_INTERRUPT_MIE,
        },
    ];
    assert_eq!(cases.len(), 2);
    for enable in cases {
        let mut words = recorded_words(enable);
        assert!(expire_table_write(&mut words), "{enable:?}");
        assert_eq!(words[STATUS].known & WALKED_SOURCES, 0, "{enable:?}");
        assert!(!holds_walk(&words), "{enable:?}");
        assert_eq!(words[ENABLE], enable, "{enable:?}");
    }
}

#[test]
fn a_forgotten_walk_is_refused_while_master_interrupt_enable_is_not_a_known_0() {
    let cases = [
        RegisterWord {
            value: KERNEL_ENABLE & !HC_INTERRUPT_MIE,
            known: !HC_INTERRUPT_MIE,
        },
        RegisterWord::known(KERNEL_ENABLE),
    ];
    assert_eq!(cases.len(), 2);
    for enable in cases {
        let mut words = recorded_words(enable);
        assert!(!expire_table_write(&mut words), "{enable:?}");
    }
}

#[test]
fn a_store_that_sets_master_interrupt_enable_after_a_settled_expiry_gives_an_unknown_line() {
    let mut words = recorded_words(RegisterWord::known(KERNEL_ENABLE & !HC_INTERRUPT_MIE));
    assert!(expire_table_write(&mut words));
    assert_eq!(request(&words), Line::Low);
    let store = RegisterStore {
        value: HC_INTERRUPT_MIE,
        own: u32::MAX,
    };
    assert!(store_enable(&mut words, store));
    assert_eq!(request(&words), Line::Unknown);
}

#[test]
fn a_forgotten_walk_settles_while_each_walked_enable_bit_is_a_known_0_and_master_interrupt_enable_is_not(
) {
    let cases = [
        RegisterWord {
            value: HC_INTERRUPT_MIE,
            known: HC_INTERRUPT_MIE | WALKED_SOURCES,
        },
        RegisterWord {
            value: 0,
            known: WALKED_SOURCES,
        },
    ];
    assert_eq!(cases.len(), 2);
    for enable in cases {
        let mut words = recorded_words(enable);
        assert!(expire_table_write(&mut words), "{enable:?}");
        assert_eq!(words[STATUS].known & WALKED_SOURCES, 0, "{enable:?}");
        assert!(!holds_walk(&words), "{enable:?}");
        assert_eq!(words[ENABLE], enable, "{enable:?}");
    }
}

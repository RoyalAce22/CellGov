//! HcInterruptStatus in an OpenHCI controller's register file, and the
//! request that the words give.

use cellgov_mem::{GuestMemory, RegisterStore, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{
    HC_INTERRUPT_RHSC, HC_INTERRUPT_SO, HC_INTERRUPT_WDH, OHCI_CONTROLLERS,
};
use cellgov_ps3_abi::lv1::device_bus::MMIO_REAL_BASE;

use super::*;

const UNKNOWN: [RegisterWord; WORDS] = [RegisterWord::UNKNOWN; WORDS];

/// The enable word that the kernel's setup stores: MIE, RHSC, UE, WDH and SO.
const SETUP_ENABLE: u32 = 0x8000_0053;

fn own(value: u32) -> RegisterStore {
    RegisterStore {
        value,
        own: u32::MAX,
    }
}

fn apply(
    words: [RegisterWord; WORDS],
    index: usize,
    store: RegisterStore,
) -> Option<[RegisterWord; WORDS]> {
    let mem = GuestMemory::new(0x1000);
    let mut words = words;
    store_register::<0>(&mut words, index, store, mem.dma_view()).then_some(words)
}

/// `words` with HcInterruptStatus and HcInterruptEnable set.
fn with(status: RegisterWord, enable: RegisterWord) -> [RegisterWord; WORDS] {
    let mut words = UNKNOWN;
    words[STATUS] = status;
    words[ENABLE] = enable;
    words
}

#[test]
fn the_status_word_is_at_offset_0xc_and_declares_only_ue_a_known_zero() {
    assert_eq!(REGISTERS[STATUS], 0xC);
    assert_eq!(
        INITIAL[STATUS],
        RegisterWord {
            value: 0,
            known: 0x10,
        }
    );
}

#[test]
fn the_software_reset_makes_every_status_bit_but_ue_a_known_zero_and_keeps_ue() {
    let set = RegisterWord {
        value: 0x10,
        known: 0x10,
    };
    for ue in [RegisterWord::UNKNOWN, set] {
        let mut words = UNKNOWN;
        words[STATUS] = RegisterWord {
            value: ue.value | 0x4000_006F,
            known: ue.known | 0x4000_006F,
        };
        let after = apply(words, COMMAND, own(HC_COMMAND_STATUS_HCR)).unwrap();
        assert_eq!(
            after[STATUS],
            RegisterWord {
                value: ue.value,
                known: 0x4000_006F | ue.known,
            },
            "{ue:?}"
        );
    }
}

#[test]
fn a_status_store_clears_each_defined_bit_it_writes_as_one_and_keeps_the_rest() {
    let words = with(RegisterWord::known(0x4000_007F), RegisterWord::UNKNOWN);
    let after = apply(words, STATUS, own(HC_INTERRUPT_RHSC | 0x8000_0080)).unwrap();
    assert_eq!(after[STATUS], RegisterWord::known(0x4000_003F));
}

/// [OHCI p:89 s:6.2.2] In USBRESET, HC processes no list and sends no SOF.
#[test]
fn a_status_store_makes_no_reserved_bit_known() {
    let mut words = UNKNOWN;
    words[CONTROL] = RegisterWord {
        value: HCFS_USB_RESET,
        known: HC_CONTROL_HCFS,
    };
    let after = apply(words, STATUS, own(u32::MAX)).unwrap();
    assert_eq!(
        after[STATUS],
        RegisterWord {
            value: 0,
            known: 0x4000_007F,
        }
    );
}

#[test]
fn a_status_store_with_a_passed_back_bit_is_refused() {
    let store = RegisterStore {
        value: 0x10,
        own: !0x1,
    };
    assert_eq!(apply(UNKNOWN, STATUS, store), None);
}

#[test]
fn a_known_zero_master_enable_requests_nothing_whatever_the_status() {
    let words = with(
        RegisterWord::known(u32::MAX),
        RegisterWord::known(0x4000_007F),
    );
    assert_eq!(request(&words), Line::Low);
}

#[test]
fn each_source_with_a_known_zero_status_or_enable_requests_nothing() {
    // SO and WDH have known 0 enables, every other source a known 0 status.
    let status = RegisterWord {
        value: HC_INTERRUPT_SO | HC_INTERRUPT_WDH,
        known: 0x4000_007F,
    };
    let enable = RegisterWord {
        value: 0x8000_0000 | 0x4000_007C,
        known: u32::MAX,
    };
    assert_eq!(request(&with(status, enable)), Line::Low);
}

/// [OHCI p:111 s:7.1.2] IR clear routes interrupts to the host bus interrupt, and IR set routes them to the System Management Interrupt.
#[test]
fn a_set_status_bit_with_its_enable_and_the_master_enable_requests_an_interrupt() {
    for bit in [HC_INTERRUPT_SO, HC_INTERRUPT_RHSC] {
        let status = RegisterWord {
            value: bit,
            known: bit,
        };
        let enable = RegisterWord {
            value: HC_INTERRUPT_MIE | bit,
            known: HC_INTERRUPT_MIE | bit,
        };
        let mut words = with(status, enable);
        words[CONTROL] = RegisterWord {
            value: 0,
            known: HC_CONTROL_IR,
        };
        assert_eq!(request(&words), Line::High, "{bit:x}");
    }
}

/// [OHCI p:111 s:7.1.2] IR clear routes interrupts to the host bus interrupt, and IR set routes them to the System Management Interrupt.
#[test]
fn an_unknown_master_enable_over_a_pending_source_is_unknown() {
    let status = RegisterWord::known(HC_INTERRUPT_WDH);
    let enable = RegisterWord {
        value: HC_INTERRUPT_WDH,
        known: HC_INTERRUPT_WDH,
    };
    let mut words = with(status, enable);
    words[CONTROL] = RegisterWord {
        value: 0,
        known: HC_CONTROL_IR,
    };
    assert_eq!(request(&words), Line::Unknown);
}

/// [OHCI p:111 s:7.1.2] IR clear routes interrupts to the host bus interrupt, and IR set routes them to the System Management Interrupt.
#[test]
fn an_enabled_source_with_an_unknown_status_bit_is_unknown() {
    let status = RegisterWord {
        value: 0,
        known: 0x4000_007F & !HC_INTERRUPT_RHSC,
    };
    let enable = RegisterWord::known(SETUP_ENABLE);
    let mut words = with(status, enable);
    words[CONTROL] = RegisterWord {
        value: 0,
        known: HC_CONTROL_IR,
    };
    assert_eq!(request(&words), Line::Unknown);
}

#[test]
fn words_of_another_length_are_unknown() {
    let short = [RegisterWord::known(0); WORDS - 1];
    assert_eq!(request(&short), Line::Unknown);
}

#[test]
fn after_the_reset_the_setup_enable_word_would_request_nothing() {
    let reset = apply(INITIAL, COMMAND, own(HC_COMMAND_STATUS_HCR)).unwrap();
    let mut words = reset;
    words[ENABLE] = RegisterWord::known(SETUP_ENABLE);
    assert_eq!(request(&words), Line::Low);
}

#[test]
fn only_the_handler_status_stores_reach_the_status_word_of_each_controller() {
    let mut mem = GuestMemory::new(0x1000);
    super::super::declare_device_mmio(&mut mem, "4.93").unwrap();
    let bases: Vec<u64> = OHCI_CONTROLLERS
        .iter()
        .filter(|c| c.firmware == "4.93")
        .map(|c| MMIO_REAL_BASE + c.region)
        .collect();
    assert_eq!(bases.len(), 2);
    // The instruction after the first status store is no writer.
    let other = OHCI_STATUS_STORES[0].store + 4;
    for base in bases {
        let real = base + HC_INTERRUPT_STATUS;
        assert_eq!(mem.register_word(real), Some(INITIAL[STATUS]), "{base:x}");
        for s in OHCI_STATUS_STORES {
            assert!(
                mem.register_store_accepted(real, HC_INTERRUPT_SO, s.store),
                "{s:?}"
            );
        }
        assert!(!mem.register_store_accepted(real, HC_INTERRUPT_SO, other));
    }
}

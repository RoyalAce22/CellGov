//! The rule of an OpenHCI controller's pointer registers, called directly.

use cellgov_mem::{GuestMemory, RegisterStore, RegisterWord};

use super::*;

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

/// The declared words with HcControl set to `control`.
fn with_control(control: RegisterWord) -> [RegisterWord; WORDS] {
    let mut words = INITIAL;
    words[CONTROL] = control;
    words
}

/// The words with a known USBRESET functional state.
fn in_reset() -> [RegisterWord; WORDS] {
    with_control(RegisterWord {
        value: HCFS_USB_RESET,
        known: HC_CONTROL_HCFS,
    })
}

#[test]
fn an_hcca_store_reads_its_low_byte_as_zero() {
    let after = apply(in_reset(), HCCA, own(0xC001_B0FF)).unwrap();
    let expected = RegisterWord {
        value: 0,
        known: !0xC001_B000,
    };
    assert_eq!(after[HCCA], expected);
}

#[test]
fn an_hcca_store_with_its_low_byte_clear_makes_every_bit_known() {
    for value in [0xC001_B000, 0xC001_B100, 0xFFFF_FF00, 0x0000_0100] {
        let after = apply(in_reset(), HCCA, own(value)).unwrap();
        assert_eq!(after[HCCA], RegisterWord::known(value), "{value:x}");
    }
}

#[test]
fn a_head_ed_store_reads_its_low_four_bits_as_zero() {
    for head in [CONTROL_HEAD, BULK_HEAD] {
        let after = apply(in_reset(), head, own(0xC001_B41F)).unwrap();
        assert_eq!(after[head], RegisterWord::known(0xC001_B410), "{head}");
    }
}

#[test]
fn a_pointer_store_outside_a_known_usbreset_is_refused() {
    // [OHCI p:111 s:7.1.2] HCFS 01b is USBRESUME and 10b is USBOPERATIONAL.
    let states = [0x40, 0x80, HCFS_USB_SUSPEND].map(|value| {
        with_control(RegisterWord {
            value,
            known: HC_CONTROL_HCFS,
        })
    });
    let unknown = with_control(RegisterWord::UNKNOWN);
    for words in states.into_iter().chain([unknown]) {
        for pointer in [HCCA, CONTROL_HEAD, BULK_HEAD] {
            assert!(
                apply(words, pointer, own(0xC001_B000)).is_none(),
                "{pointer}"
            );
        }
    }
}

#[test]
fn a_pointer_store_with_a_passed_back_bit_is_refused() {
    let store = RegisterStore {
        value: 0xC001_B000,
        own: !0x1000,
    };
    assert!(apply(in_reset(), HCCA, store).is_none());
}

#[test]
fn a_software_reset_returns_each_pointer_register_to_its_declared_state() {
    let mut words = in_reset();
    for pointer in [HCCA, CONTROL_HEAD, BULK_HEAD] {
        words = apply(words, pointer, own(0xC001_B000)).unwrap();
    }
    let after = apply(words, COMMAND, own(HC_COMMAND_STATUS_HCR)).unwrap();
    for pointer in [HCCA, CONTROL_HEAD, BULK_HEAD] {
        assert_eq!(after[pointer], INITIAL[pointer], "{pointer}");
    }
}

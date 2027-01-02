//! The rule of an OpenHCI controller's register file, called directly.

use cellgov_mem::{GuestMemory, RegisterStore, RegisterWord};

use super::*;

const UNKNOWN: [RegisterWord; WORDS] = [RegisterWord::UNKNOWN; WORDS];

fn own(value: u32) -> RegisterStore {
    RegisterStore {
        value,
        own: u32::MAX,
    }
}

/// Applies `store` to the word at `index` of a copy of `words`, or returns
/// `None` when the rule refuses it.
fn apply(
    words: [RegisterWord; WORDS],
    index: usize,
    store: RegisterStore,
) -> Option<[RegisterWord; WORDS]> {
    let mem = GuestMemory::new(0x1000);
    let mut words = words;
    store_register::<0>(&mut words, index, store, mem.dma_view()).then_some(words)
}

/// The words after the kernel's interrupt disable store.
fn disabled() -> [RegisterWord; WORDS] {
    apply(UNKNOWN, DISABLE, own(u32::MAX)).unwrap()
}

#[test]
fn an_all_ones_disable_makes_each_enable_a_known_zero_and_no_reserved_bit_known() {
    let words = disabled();
    let enables = RegisterWord {
        value: 0,
        known: 0xC000_007F,
    };
    assert_eq!((words[ENABLE], words[DISABLE]), (enables, enables));
}

#[test]
fn a_disable_store_keeps_each_enable_it_writes_as_zero() {
    let mut words = UNKNOWN;
    words[ENABLE] = RegisterWord::known(0x8000_0042);
    let after = apply(words, DISABLE, own(0x2)).unwrap();
    let expected = RegisterWord {
        value: 0x8000_0040,
        known: u32::MAX,
    };
    assert_eq!((after[ENABLE], after[DISABLE]), (expected, expected));
}

#[test]
fn a_disable_store_with_a_passed_back_bit_is_refused() {
    let store = RegisterStore {
        value: 0,
        own: !0x40,
    };
    assert_eq!(apply(UNKNOWN, DISABLE, store), None);
}

#[test]
fn the_software_reset_sets_the_reset_words_and_keeps_routing_and_wakeup_connected() {
    let mut words = UNKNOWN;
    // IR a known 1, RWC a known 0, every list bit a known 1.
    words[CONTROL] = RegisterWord {
        value: 0x13F,
        known: 0x33F,
    };
    let after = apply(words, COMMAND, own(HC_COMMAND_STATUS_HCR)).unwrap();
    assert_eq!(
        after[CONTROL],
        RegisterWord {
            value: 0x1C0,
            known: 0x7FF,
        }
    );
    assert_eq!(
        after[COMMAND],
        RegisterWord {
            value: 0,
            known: 0x3_000F,
        }
    );
    let enables = RegisterWord {
        value: 0,
        known: 0x4000_007F,
    };
    assert_eq!((after[ENABLE], after[DISABLE]), (enables, enables));
}

#[test]
fn a_command_store_other_than_the_reset_alone_is_refused() {
    // (stored word, own bits)
    let cases: &[(u32, u32)] = &[(0, u32::MAX), (0x3, u32::MAX), (0x2, u32::MAX), (0x1, !0x2)];
    assert_eq!(cases.len(), 4);
    for &(value, own_bits) in cases {
        let store = RegisterStore {
            value,
            own: own_bits,
        };
        assert_eq!(
            apply(UNKNOWN, COMMAND, store),
            None,
            "{value:x} {own_bits:x}"
        );
    }
}

#[test]
fn the_list_clear_keeps_each_passed_back_bit_once_every_source_is_disabled() {
    // The kernel's list clear sets the list enables itself and passes
    // ControlBulkServiceRatio back.
    let store = RegisterStore {
        value: 0,
        own: 0x3C,
    };
    assert_eq!(apply(UNKNOWN, CONTROL, store), None);
    let after = apply(disabled(), CONTROL, store).unwrap();
    assert_eq!(
        after[CONTROL],
        RegisterWord {
            value: 0,
            known: 0x3C,
        }
    );
}

#[test]
fn the_usbreset_store_after_the_reset_keeps_routing_and_wakeup_connected_unknown() {
    let reset = apply(disabled(), COMMAND, own(HC_COMMAND_STATUS_HCR)).unwrap();
    // The commit gives the rule IR, RWC and the reserved bits as passed back.
    let store = RegisterStore {
        value: 0,
        own: 0x4FF,
    };
    let after = apply(reset, CONTROL, store).unwrap();
    assert_eq!(
        after[CONTROL],
        RegisterWord {
            value: 0,
            known: 0x4FF,
        }
    );
}

#[test]
fn a_control_store_that_resumes_suspends_or_sets_any_other_bit_is_refused() {
    let reset = apply(disabled(), COMMAND, own(HC_COMMAND_STATUS_HCR)).unwrap();
    // (stored word, why the rule refuses it)
    let cases: &[(u32, &str)] = &[
        (0x40, "USBRESUME"),
        (0xC0, "USBSUSPEND"),
        (0x04, "PeriodicListEnable"),
        (0x01, "ControlBulkServiceRatio"),
        (0x100, "InterruptRouting"),
        (0x400, "RemoteWakeupEnable"),
        (0x800, "a reserved bit"),
    ];
    assert_eq!(cases.len(), 7);
    for &(value, why) in cases {
        assert_eq!(apply(reset, CONTROL, own(value)), None, "{why}");
    }
    assert!(apply(reset, CONTROL, own(0)).is_some());
}

#[test]
fn a_control_store_that_passes_back_part_of_the_functional_state_is_refused() {
    let reset = apply(disabled(), COMMAND, own(HC_COMMAND_STATUS_HCR)).unwrap();
    // The bit of the functional state that the store passes back.
    let passed: &[u32] = &[0x40, 0x80];
    assert_eq!(passed.len(), 2);
    for &bit in passed {
        let store = RegisterStore {
            value: 0,
            own: !bit,
        };
        assert_eq!(apply(reset, CONTROL, store), None, "{bit:x}");
    }
    let both = RegisterStore {
        value: 0,
        own: !HC_CONTROL_HCFS,
    };
    assert!(apply(reset, CONTROL, both).is_some());
}

#[test]
fn a_usbreset_store_while_the_reset_bit_is_unknown_or_set_is_refused() {
    let mut words = disabled();
    assert_eq!(apply(words, CONTROL, own(0)), None);
    words[COMMAND] = RegisterWord::known(HC_COMMAND_STATUS_HCR);
    assert_eq!(apply(words, CONTROL, own(0)), None);
}

#[test]
fn a_store_to_hcinterruptenable_that_passes_bits_back_is_refused() {
    // (stored word, own bits)
    let cases: &[(u32, u32)] = &[(0x8000_0053, 0), (0x8000_0053, !0x40), (0, !0x8000_0000)];
    assert_eq!(cases.len(), 3);
    for &(value, own_bits) in cases {
        let passed = RegisterStore {
            value,
            own: own_bits,
        };
        assert_eq!(
            apply(disabled(), ENABLE, passed),
            None,
            "{value:x} {own_bits:x}"
        );
    }
    assert!(apply(disabled(), ENABLE, own(0x8000_0053)).is_some());
}

#[test]
fn a_usbreset_store_keeps_the_state_of_each_bit_it_passes_back() {
    let mut reset = apply(disabled(), COMMAND, own(HC_COMMAND_STATUS_HCR)).unwrap();
    // InterruptRouting is a known 1 after the reset.
    reset[CONTROL] = RegisterWord {
        value: 0x1C0,
        known: 0x5FF,
    };
    let store = RegisterStore {
        value: 0,
        own: 0x4FF,
    };
    let after = apply(reset, CONTROL, store).unwrap();
    assert_eq!(
        after[CONTROL],
        RegisterWord {
            value: 0x100,
            known: 0x5FF,
        }
    );
}

#[test]
fn a_root_hub_or_frame_store_with_a_passed_back_bit_is_refused() {
    let mut in_reset = UNKNOWN;
    in_reset[CONTROL] = RegisterWord {
        value: HCFS_USB_RESET,
        known: HC_CONTROL_HCFS,
    };
    let store = RegisterStore {
        value: 0,
        own: !0x1000,
    };
    let registers = [RH_A, RH_B, FM_INTERVAL, PERIODIC_START];
    assert_eq!(registers.len(), 4);
    for index in registers {
        assert!(apply(in_reset, index, own(0)).is_some(), "{index}");
        assert_eq!(apply(in_reset, index, store), None, "{index}");
    }
}

#[test]
fn a_second_root_hub_store_keeps_the_fields_that_the_first_made_known() {
    let mut in_reset = UNKNOWN;
    in_reset[CONTROL] = RegisterWord {
        value: HCFS_USB_RESET,
        known: HC_CONTROL_HCFS,
    };
    for index in [RH_A, RH_B] {
        let first = apply(in_reset, index, own(u32::MAX)).expect("the first store lands");
        assert_ne!(first[index].known, 0, "{index}");
        let again = apply(first, index, own(u32::MAX)).expect("the second store lands");
        assert_eq!(again[index], first[index], "{index}");
        let other = apply(first, index, own(0)).expect("the other store lands");
        assert_eq!(other[index].known, first[index].known, "{index}");
        assert_ne!(other[index].value, first[index].value, "{index}");
    }
}

#[test]
fn a_store_to_a_file_of_another_length_is_refused() {
    let mem = GuestMemory::new(0x1000);
    let mut short = [RegisterWord::UNKNOWN; WORDS - 1];
    let accepted = store_register::<0>(&mut short, DISABLE, own(u32::MAX), mem.dma_view());
    assert!(!accepted);
    let mut long = [RegisterWord::UNKNOWN; WORDS + 1];
    let accepted = store_register::<0>(&mut long, DISABLE, own(u32::MAX), mem.dma_view());
    assert!(!accepted);
}

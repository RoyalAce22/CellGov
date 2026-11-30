//! A write-1-to-clear of HcInterruptStatus while the controller can set a
//! status bit again.

use std::collections::BTreeSet;

use cellgov_mem::{GuestMemory, RegisterStore, RegisterWord};

use super::*;

const UNKNOWN: [RegisterWord; WORDS] = [RegisterWord::UNKNOWN; WORDS];

/// The HCFS value of the USBOPERATIONAL state.
///
/// [OHCI p:111 s:7.1.2] HCFS encodes 10b USBOPERATIONAL.
const USB_OPERATIONAL: u32 = 0x80;

/// The HCFS value of the USBRESUME state.
///
/// [OHCI p:111 s:7.1.2] HCFS encodes 01b USBRESUME.
const USB_RESUME: u32 = 0x40;

/// Every defined status bit, each a known 1.
const ALL_SET: RegisterWord = RegisterWord::known(0x4000_007F);

/// SO, WDH, UE, SF and FNO: the bits that a running controller with no
/// walk on record can set again.
const RUNNING_NO_WALK: u32 = 0x37;

/// SF and FNO: the bits that a running controller with a walk on record
/// can set again.
const RUNNING_WALK: u32 = 0x24;

/// `words` with HCFS a known `state` and every status bit a known 1.
fn in_state(state: u32) -> [RegisterWord; WORDS] {
    let mut words = UNKNOWN;
    words[CONTROL] = RegisterWord {
        value: state,
        known: HC_CONTROL_HCFS,
    };
    words[STATUS] = ALL_SET;
    words
}

/// `words` with the interrupt table at real address 0x1000 on record.
fn walked(mut words: [RegisterWord; WORDS]) -> [RegisterWord; WORDS] {
    let read: BTreeSet<u64> = (0..32).map(|slot| 0x1000 + 4 * slot).collect();
    assert!(record::record_walk(&mut words, &read));
    words
}

/// The status word after a store of `value` to HcInterruptStatus.
fn cleared(mut words: [RegisterWord; WORDS], value: u32) -> RegisterWord {
    let mem = GuestMemory::new(0x1000);
    let store = RegisterStore {
        value,
        own: u32::MAX,
    };
    assert!(store_register(&mut words, STATUS, store, mem.dma_view()));
    words[STATUS]
}

#[test]
fn in_usbreset_or_usbsuspend_each_cleared_bit_becomes_a_known_zero() {
    for state in [HCFS_USB_RESET, HCFS_USB_SUSPEND] {
        let status = cleared(in_state(state), u32::MAX);
        assert_eq!(status, RegisterWord::known(0), "{state:#x}");
    }
}

#[test]
fn a_running_controller_with_no_walk_keeps_the_walked_and_frame_bits_unknown() {
    for state in [USB_OPERATIONAL, USB_RESUME] {
        let status = cleared(in_state(state), u32::MAX);
        assert_eq!(
            status,
            RegisterWord {
                value: 0,
                known: !RUNNING_NO_WALK,
            },
            "{state:#x}"
        );
    }
}

#[test]
fn a_running_controller_with_a_walk_keeps_only_the_frame_bits_unknown() {
    let status = cleared(walked(in_state(USB_OPERATIONAL)), u32::MAX);
    assert_eq!(
        status,
        RegisterWord {
            value: 0,
            known: !RUNNING_WALK,
        }
    );
}

#[test]
fn an_unknown_functional_state_counts_as_running() {
    let mut words = in_state(0);
    words[CONTROL] = RegisterWord::UNKNOWN;
    assert_eq!(
        cleared(words, u32::MAX),
        RegisterWord {
            value: 0,
            known: !RUNNING_NO_WALK,
        }
    );
    assert_eq!(
        cleared(walked(words), u32::MAX),
        RegisterWord {
            value: 0,
            known: !RUNNING_WALK,
        }
    );
}

#[test]
fn a_running_controller_still_clears_rd_rhsc_and_oc_to_a_known_zero() {
    let rd_rhsc_oc = 0x4000_0048;
    let status = cleared(in_state(USB_OPERATIONAL), rd_rhsc_oc);
    assert_eq!(
        status,
        RegisterWord {
            value: 0x4000_007F & !rd_rhsc_oc,
            known: u32::MAX,
        }
    );
}

//! A write-1-to-clear of HcInterruptStatus while the controller can set a
//! status bit again.

use std::collections::BTreeSet;

use cellgov_mem::{GuestMemory, RegisterStore, RegisterWord};

use super::*;

const UNKNOWN: [RegisterWord; WORDS] = [RegisterWord::UNKNOWN; WORDS];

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
/// and no list that can run can set again.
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

/// WDH and UE: the bits that a Control or Bulk list can set.
///
/// [OHCI p:112 s:7.1.3] As long as ControlListFilled is 0, HC does not start to process the Control list. HC sets it to 1 only when it finds a TD on the list.
/// [OHCI p:114 s:7.1.4] HC sets WDH after it writes HcDoneHead to HccaDoneHead, and UE when it detects a system error not related to USB.
const LISTS: u32 = 0x12;

/// `words` with the interrupt table at real address 0x1000 on record, and
/// each bit of HcCommandStatus a known 0, as the start leaves them.
fn walked(words: [RegisterWord; WORDS]) -> [RegisterWord; WORDS] {
    walked_with(words, RegisterWord::known(0))
}

/// `words` with the interrupt table at real address 0x1000 on record, and
/// HcCommandStatus `command`.
fn walked_with(mut words: [RegisterWord; WORDS], command: RegisterWord) -> [RegisterWord; WORDS] {
    let read: BTreeSet<u64> = (0..32).map(|slot| 0x1000 + 4 * slot).collect();
    assert!(record::record_walk(&mut words, &read));
    words[COMMAND] = command;
    words
}

/// The status word after a store of `value` to HcInterruptStatus.
fn cleared(mut words: [RegisterWord; WORDS], value: u32) -> RegisterWord {
    let mem = GuestMemory::new(0x1000);
    let store = RegisterStore {
        value,
        own: u32::MAX,
    };
    assert!(store_register::<0>(
        &mut words,
        STATUS,
        store,
        mem.dma_view()
    ));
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
    for state in [HCFS_USB_OPERATIONAL, USB_RESUME] {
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
fn a_running_controller_with_a_walk_keeps_wdh_and_ue_unknown_only_while_a_list_can_run() {
    let clf = HC_COMMAND_STATUS_CLF;
    let blf = HC_COMMAND_STATUS_BLF;
    let cases = [
        (RegisterWord::known(0), RUNNING_WALK),
        (RegisterWord::known(blf), RUNNING_WALK | LISTS),
        (RegisterWord::known(clf), RUNNING_WALK | LISTS),
        (
            RegisterWord {
                value: 0,
                known: !blf,
            },
            RUNNING_WALK | LISTS,
        ),
        (
            RegisterWord {
                value: 0,
                known: !clf,
            },
            RUNNING_WALK | LISTS,
        ),
        (RegisterWord::UNKNOWN, RUNNING_WALK | LISTS),
    ];
    for (command, unknown) in cases {
        let words = walked_with(in_state(HCFS_USB_OPERATIONAL), command);
        assert_eq!(
            cleared(words, u32::MAX),
            RegisterWord {
                value: 0,
                known: !unknown,
            },
            "{command:?}"
        );
    }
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
    let status = cleared(in_state(HCFS_USB_OPERATIONAL), rd_rhsc_oc);
    assert_eq!(
        status,
        RegisterWord {
            value: 0x4000_007F & !rd_rhsc_oc,
            known: u32::MAX,
        }
    );
}

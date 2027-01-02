//! The walk record and the owned-range words of a companion controller
//! across a software reset and a move to USBRESET.

use std::collections::BTreeSet;

use cellgov_mem::{GuestMemory, RegisterStore, RegisterWord};

use super::*;

/// Words with every source enable and HostControllerReset a known 0, the
/// interrupt table at real address 0x1000 on record, and the owned-range
/// words naming an HCCA at real address 0x1000.
fn walked() -> [RegisterWord; WORDS] {
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    words[ENABLE] = RegisterWord::known(0);
    words[DISABLE] = RegisterWord::known(0);
    words[COMMAND] = RegisterWord::known(0);
    words[OWNED] = RegisterWord::known(0);
    words[OWNED + 1] = RegisterWord::known(0x1000);
    let read: BTreeSet<u64> = (0..32).map(|slot| 0x1000 + 4 * slot).collect();
    assert!(record::record_walk(&mut words, &read));
    assert!(record::holds_walk(&words));
    assert_eq!(
        words[OWNED..],
        [RegisterWord::known(0), RegisterWord::known(0x1000)]
    );
    words
}

fn apply(
    mut words: [RegisterWord; WORDS],
    index: usize,
    store: RegisterStore,
) -> [RegisterWord; WORDS] {
    let mem = GuestMemory::new(0x1000);
    assert!(store_register::<0>(
        &mut words,
        index,
        store,
        mem.dma_view()
    ));
    words
}

fn own(value: u32) -> RegisterStore {
    RegisterStore {
        value,
        own: u32::MAX,
    }
}

#[test]
fn a_software_reset_empties_the_record_and_keeps_the_owned_range_words() {
    let before = walked();
    let after = apply(before, COMMAND, own(HC_COMMAND_STATUS_HCR));
    assert!(!record::holds_walk(&after));
    assert_eq!(after[OWNED..], before[OWNED..]);
}

#[test]
fn a_store_that_sets_usbreset_empties_the_record_and_keeps_the_owned_range_words() {
    let before = walked();
    let after = apply(before, CONTROL, own(HCFS_USB_RESET));
    assert!(!record::holds_walk(&after));
    assert_eq!(after[OWNED..], before[OWNED..]);
}

#[test]
fn a_store_that_passes_the_functional_state_back_keeps_the_record() {
    let before = walked();
    let store = RegisterStore {
        value: 0,
        own: !HC_CONTROL_HCFS & !CONTROL_OVERWRITES,
    };
    let after = apply(before, CONTROL, store);
    assert_eq!(after[RECORD..], before[RECORD..]);
}

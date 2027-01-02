//! The frame list size of the periodic walk: the kernel's write-back of
//! USBCMD reads only the entries that the Frame List Size field of USBCMD
//! selects.

use cellgov_mem::{GuestMemory, RegisterStore, RegisterWord};
use cellgov_ps3_abi::hw::ehci::LINK_TERMINATE;

use super::periodic_enable_rule_tests::{
    enable, frame_list, put, running_words, FLS, FRAME_LIST, KERNEL_ENABLE, START_UNKNOWN, WINDOW,
};
use super::{apply_store, test_memory, CMD, WORDS};

/// A frame list entry that links to bus address 0, outside the window.
const OUTSIDE: u32 = 0;

/// The words and the write-back with Frame List Size `size`.
fn sized(size: u32) -> ([RegisterWord; WORDS], u32) {
    let mut words = running_words();
    words[CMD].value = (words[CMD].value & !FLS) | (size << 2);
    (words, (KERNEL_ENABLE & !FLS) | (size << 2))
}

/// The frame list of idle queue heads with entry `entry` linked outside
/// the window.
fn bad_entry(entry: u32) -> GuestMemory {
    let mut mem = frame_list(LINK_TERMINATE);
    put(&mut mem, WINDOW, FRAME_LIST + entry * 4, OUTSIDE);
    mem
}

#[test]
fn the_kernels_enable_lands_when_each_entry_past_its_256_links_outside_the_window() {
    assert!(enable(running_words(), &frame_list(OUTSIDE), KERNEL_ENABLE).is_some());
}

#[test]
fn the_walk_reads_the_entries_that_the_frame_list_size_selects() {
    // [EHCI p:19 s:2.3.1] Frame List Size 00b selects 1024 entries, 01b 512 and 10b 256.
    let cases = [
        (0b10, 255, false),
        (0b10, 256, true),
        (0b01, 511, false),
        (0b01, 512, true),
        (0b00, 1023, false),
    ];
    assert_eq!(cases.len(), 5);
    for (size, entry, lands) in cases {
        let (words, value) = sized(size);
        assert_eq!(
            enable(words, &bad_entry(entry), value).is_some(),
            lands,
            "size {size:#b} entry {entry}"
        );
    }
}

#[test]
fn a_reserved_frame_list_size_refuses_the_enable() {
    let (words, value) = sized(0b11);
    assert_eq!(enable(words, &frame_list(LINK_TERMINATE), value), None);
}

#[test]
fn an_unknown_frame_list_size_reads_1024_entries() {
    let walk = |mem: &GuestMemory, unknown: u32| {
        let mut words = running_words();
        words[CMD].known &= !unknown;
        let store = RegisterStore {
            value: KERNEL_ENABLE,
            own: !(START_UNKNOWN | FLS),
        };
        apply_store("4.93", &[], &[], &mut words, CMD, store, test_memory(mem))
    };
    let unknown_bits = [FLS, 0x04, 0x08];
    assert_eq!(unknown_bits.len(), 3);
    for unknown in unknown_bits {
        assert!(walk(&frame_list(LINK_TERMINATE), unknown), "{unknown:#x}");
        assert!(!walk(&bad_entry(1023), unknown), "{unknown:#x}");
    }
}

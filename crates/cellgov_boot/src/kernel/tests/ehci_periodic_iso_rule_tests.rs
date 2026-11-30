//! The isochronous elements of the periodic schedule: the kernel's
//! write-back of USBCMD lands over an iTD and an siTD that the controller
//! skips, and the rule refuses it over one that the controller can execute.

use cellgov_mem::{DmaWindow, DmaWindowChange, GuestMemory};
use cellgov_ps3_abi::hw::ehci::LINK_TERMINATE;

use super::periodic_enable_rule_tests::{
    enable, frame_list, put, queue_head, running_words, HALTED_TOKEN, KERNEL_ENABLE, LAST_ENTRY,
    QH, QHS, WINDOW,
};

/// The test siTD.
const SITD: u32 = 0xC000_0400;

/// The test iTD.
const ITD: u32 = 0xC000_0500;

/// An siTD that the controller can execute.
const ACTIVE_SITD: u32 = 0xC000_0600;

/// An iTD at entry 248 of the frame list, in the last 32 bytes of the
/// kernel's list.
const LAST_ITD: u32 = LAST_ENTRY - 7 * 4;

/// The length of a window that ends at the end of the kernel's list.
const TO_LIST_END: u64 = LAST_ENTRY as u64 + 4 - 0xC000_0000;

fn map_window(mem: &mut GuestMemory, length: u64) {
    mem.apply_dma_window_change(DmaWindowChange::Close { bus: 1, device: 1 })
        .unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(DmaWindow { length, ..WINDOW }))
        .unwrap();
}

/// A frame list whose eight queue heads link to the shape of the kernel's
/// tail:
/// - an siTD whose words are 0 apart from its link to an iTD;
/// - an iTD whose words are 0 apart from a terminating link.
fn kernel_tail() -> GuestMemory {
    let mut mem = frame_list(LINK_TERMINATE);
    for i in 0..8 {
        queue_head(&mut mem, QHS + i * QH, SITD | 4, 0, HALTED_TOKEN);
    }
    put(&mut mem, WINDOW, SITD, ITD);
    put(&mut mem, WINDOW, ITD, LINK_TERMINATE);
    mem
}

#[test]
fn the_enable_over_an_inactive_sitd_and_itd_lands() {
    assert!(enable(running_words(), &kernel_tail(), KERNEL_ENABLE).is_some());
}

#[test]
fn the_back_pointer_of_an_inactive_sitd_is_not_read() {
    let mut mem = kernel_tail();
    put(&mut mem, WINDOW, SITD + 0x18, ACTIVE_SITD);
    // [EHCI p:39 s:3.4.3] Status 0x82: Active = 1 and SplitXstate = Do Complete Split.
    put(&mut mem, WINDOW, ACTIVE_SITD + 0xC, 0x82);
    put(&mut mem, WINDOW, ACTIVE_SITD + 0x8, 0x0101);
    assert!(enable(running_words(), &mem, KERNEL_ENABLE).is_some());
}

#[test]
fn an_active_transaction_in_any_slot_of_the_itd_refuses_the_enable() {
    let slots: Vec<u32> = (0..8).map(|slot| ITD + 4 + slot * 4).collect();
    assert_eq!(slots.len(), 8);
    for word in slots {
        let mut mem = kernel_tail();
        put(&mut mem, WINDOW, word, 1 << 31);
        assert_eq!(
            enable(running_words(), &mem, KERNEL_ENABLE),
            None,
            "{word:#x}"
        );
    }
}

#[test]
fn an_sitd_the_controller_could_execute_or_an_unreadable_element_refuses_the_enable() {
    type Change = fn(&mut GuestMemory);
    let cases: [(&str, Change); 6] = [
        ("sitd active", |m| put(m, WINDOW, SITD + 0xC, 0x80)),
        ("sitd s-mask", |m| put(m, WINDOW, SITD + 0x8, 0x01)),
        ("sitd c-mask", |m| put(m, WINDOW, SITD + 0x8, 0x0100)),
        ("itd outside the window", |m| {
            put(m, WINDOW, SITD, 0xD000_0000)
        }),
        ("sitd outside the window", |m| {
            put(m, WINDOW, LAST_ENTRY, 0xD000_0004)
        }),
        ("fstn link of the itd", |m| {
            put(m, WINDOW, ITD, 0xC000_0700 | 6)
        }),
    ];
    assert_eq!(cases.len(), 6);
    for (what, change) in cases {
        let mut mem = kernel_tail();
        change(&mut mem);
        assert_eq!(enable(running_words(), &mem, KERNEL_ENABLE), None, "{what}");
    }
}

#[test]
fn an_itd_whose_last_transaction_word_is_past_the_window_refuses_the_enable() {
    let mut mem = kernel_tail();
    // Entry 248 links to the iTD at its own address. Entries 249 to 255 and
    // the word after them are the iTD's transaction words 0 to 7. Each holds
    // a terminating link, which has Active = 0.
    put(&mut mem, WINDOW, LAST_ITD, LAST_ITD);
    for entry in (LAST_ITD + 4..=LAST_ENTRY).step_by(4) {
        put(&mut mem, WINDOW, entry, LINK_TERMINATE);
    }
    map_window(&mut mem, TO_LIST_END);
    assert_eq!(enable(running_words(), &mem, KERNEL_ENABLE), None);
    map_window(&mut mem, TO_LIST_END + 4);
    assert!(enable(running_words(), &mem, KERNEL_ENABLE).is_some());
}

#[test]
fn a_queue_head_reached_again_as_an_itd_is_read_as_an_itd() {
    let mut mem = kernel_tail();
    put(&mut mem, WINDOW, LAST_ENTRY, QHS);
    assert!(enable(running_words(), &mem, KERNEL_ENABLE).is_some());
    put(&mut mem, WINDOW, QHS + 0x1C, 1 << 31);
    assert_eq!(enable(running_words(), &mem, KERNEL_ENABLE), None);
}

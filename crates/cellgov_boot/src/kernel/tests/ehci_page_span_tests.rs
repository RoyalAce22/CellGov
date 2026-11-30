//! A schedule structure that crosses a 4K page: the periodic enable is
//! refused over a queue head or an iTD that crosses one, even when each
//! word that the walk reads is inside the window.

use cellgov_mem::{DmaWindow, DmaWindowChange, GuestMemory};
use cellgov_ps3_abi::hw::ehci::LINK_TERMINATE;

use super::periodic_enable_rule_tests::{
    enable, frame_list, put, queue_head, running_words, HALTED_TOKEN, KERNEL_ENABLE, QHS, WINDOW,
};

/// The last 32-byte slot of the frame list's page. A queue head or an iTD
/// here crosses into the next page. The walk reads only the first 256
/// entries of the list, so a test structure can lie over the entries past
/// them. Those entries hold a terminating link, which has Active = 0.
const PAGE_END_SLOT: u32 = 0xC000_1FE0;

/// The slot before [`PAGE_END_SLOT`]. A queue head or an iTD here ends at
/// or before the end of the page.
const PAGE_INNER_SLOT: u32 = 0xC000_1FC0;

/// A frame list whose first queue head links to the element at `link`,
/// with a window that covers three pages, so the walk can read each word
/// of a structure at [`PAGE_END_SLOT`].
fn reaching(link: u32) -> GuestMemory {
    let mut mem = frame_list(LINK_TERMINATE);
    put(&mut mem, WINDOW, QHS, link);
    mem.apply_dma_window_change(DmaWindowChange::Close { bus: 1, device: 1 })
        .unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(DmaWindow {
        length: 0x3000,
        ..WINDOW
    }))
    .unwrap();
    mem
}

#[test]
fn a_halted_queue_head_that_crosses_a_page_refuses_the_enable() {
    for (at, lands) in [(PAGE_INNER_SLOT, true), (PAGE_END_SLOT, false)] {
        let mut mem = reaching(at | 2);
        queue_head(&mut mem, at, LINK_TERMINATE, 0, HALTED_TOKEN);
        let words = enable(running_words(), &mem, KERNEL_ENABLE);
        assert_eq!(words.is_some(), lands, "{at:#x}");
    }
}

#[test]
fn an_inactive_itd_that_crosses_a_page_refuses_the_enable() {
    for (at, lands) in [(PAGE_INNER_SLOT, true), (PAGE_END_SLOT, false)] {
        let mut mem = reaching(at);
        put(&mut mem, WINDOW, at, LINK_TERMINATE);
        let words = enable(running_words(), &mem, KERNEL_ENABLE);
        assert_eq!(words.is_some(), lands, "{at:#x}");
    }
}

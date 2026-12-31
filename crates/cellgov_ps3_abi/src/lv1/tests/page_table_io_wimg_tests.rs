//! The WIMG that lv1's `write_htab_entry` writer stores for a page above
//! [`STORED_MEMORY_LIMIT`].

use std::collections::BTreeSet;

use super::*;
use crate::hw::audio_output::{
    dmac, DMAC_CHANNELS, DMAC_DEST, DMAC_DMASIZE, DMAC_KICK, DMAC_SOURCE,
};
use crate::hw::audio_register::AUDIO_REGISTERS_AT_START;
use crate::hw::ehci::EHCI_CONTROLLERS;
use crate::hw::ohci::OHCI_CONTROLLERS;
use crate::hw::ppu_mmu::PTE_N;
use crate::lv1::device_bus::MMIO_REAL_BASE;
use crate::lv1::gpu::AUDIO_REGISTER_BASE;

/// Each real address and the WIMG for a caller with G clear, then with G
/// set, as the writer's branches give them. The addresses are literals
/// from the writer's compares [OFW-4.93 lv1 a:0x2D3178-0x2D31C4].
const CASES: [(u64, u64, u64); 7] = [
    (0x240_0301_0000, PTE_I | PTE_G, PTE_I | PTE_G),
    (0x280_8000_1000, PTE_I, PTE_I | PTE_G),
    (0x200_0000_0000, PTE_I, PTE_I | PTE_G),
    (0x200_0004_0000, PTE_I | PTE_G, PTE_I | PTE_G),
    (0x200_0008_0000, PTE_I, PTE_I | PTE_G),
    (0x1_0000_0000, PTE_I | PTE_G, PTE_I | PTE_G),
    (0x200_0040_0000, PTE_I | PTE_G, PTE_I | PTE_G),
];

#[test]
fn each_io_branch_stores_its_wimg_for_both_caller_g_bits() {
    assert_eq!(CASES.len(), 7);
    for (real, without_g, with_g) in CASES {
        assert_eq!(stored_io_wimg(0, real), without_g, "{real:#x} with G clear");
        assert_eq!(stored_io_wimg(PTE_G, real), with_g, "{real:#x} with G set");
    }
}

#[test]
fn each_page_of_modelled_device_registers_is_stored_caching_inhibited() {
    // A USB controller's register words lie in the first page of its region.
    let companions = OHCI_CONTROLLERS.iter().map(|c| MMIO_REAL_BASE + c.region);
    let enhanced = EHCI_CONTROLLERS.iter().map(|c| MMIO_REAL_BASE + c.region);
    // The audio register words are the control registers and four registers
    // of each DMA channel.
    let controls = AUDIO_REGISTERS_AT_START.iter().map(|start| start.register);
    let channels = (0..DMAC_CHANNELS).flat_map(|channel| {
        [DMAC_KICK, DMAC_SOURCE, DMAC_DEST, DMAC_DMASIZE].map(|register| dmac(channel, register))
    });
    let audio = controls
        .chain(channels)
        .map(|register| AUDIO_REGISTER_BASE + register);
    let pages: BTreeSet<u64> = companions
        .chain(enhanced)
        .chain(audio)
        .map(|real| real & !0xFFF)
        .collect();
    // Two OpenHCI pages, two EHCI pages and four audio pages.
    assert_eq!(pages.len(), 8);
    for real in pages {
        assert!(real > STORED_MEMORY_LIMIT, "{real:#x}");
        for caller in [0, PTE_G] {
            assert_eq!(stored_io_wimg(caller, real) & PTE_I, PTE_I, "{real:#x}");
        }
    }
}

#[test]
fn the_caller_g_block_ends_256_mb_past_its_base() {
    assert_eq!(stored_io_wimg(0, 0x280_8FFF_F000), PTE_I);
    assert_eq!(stored_io_wimg(0, 0x280_9000_0000), PTE_I | PTE_G);
}

#[test]
fn an_io_entry_drops_the_callers_w_and_m() {
    // The writer clears W and M above the memory limit [OFW-4.93 lv1 a:0x2D31C8-0x2D31D4].
    // W is bit 57 of doubleword 1.
    let doubleword1 = doubleword_bit(57) | PTE_M | 0x2;
    assert_eq!(
        stored_io_doubleword1(doubleword1, 0x240_0301_0000, 0),
        0x240_0301_0000 | PTE_I | PTE_G | 0x2
    );
}

#[test]
fn the_kernels_mmio_entry_stores_i_and_g_with_its_n_and_pp() {
    // This input comes from the kernel's first MMIO page.
    let doubleword1 = 0x0000_4000_0007_002C;
    assert_eq!(
        stored_io_doubleword1(doubleword1, 0x240_0301_0000, 0),
        0x240_0301_0000 | PTE_I | PTE_G | PTE_N
    );
}

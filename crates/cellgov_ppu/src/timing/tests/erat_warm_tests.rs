//! A load or a store fills the data ERAT with the block of its address,
//! and waits when the ERAT does not hold that block. A later touch or
//! access of that block pays no ERAT miss.
//!
//! The costs of a miss are [`k::PPU_TOUCH_DERAT_MISS_CYCLES`],
//! [`k::PPU_DERAT_MISS_CYCLES`] and, for each block of an access across two
//! blocks, [`k::PPU_DERAT_CROSS_MISS_CYCLES`]. They come from the
//! `ppu_issue_touch_page`, `ppu_issue_derat_access`,
//! `ppu_issue_derat_memory` and `ppu_issue_derat_cross` captures, which the
//! constants' docs describe.

use super::{Caches, Operand};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// An address in a 4 KB block no test row shares.
const BLOCK_A: u64 = 0x100_0000;
/// An address in a different 4 KB block, in another ERAT class.
const BLOCK_B: u64 = BLOCK_A + 0x1000;

fn at(ea: u64) -> Operand {
    Operand::untranslated(ea, 8)
}

/// The cycles a touch of `ea` waits for the ERAT in `caches`.
fn touch_wait(caches: &mut Caches, ea: u64) -> u64 {
    caches.touch_translation(ea, Some(ea))
}

#[test]
fn a_touch_of_a_block_no_access_has_translated_waits_for_the_erat() {
    let mut caches = Caches::new();
    assert_eq!(
        touch_wait(&mut caches, BLOCK_A),
        k::PPU_TOUCH_DERAT_MISS_CYCLES
    );
}

#[test]
fn an_access_fills_the_erat_with_its_block_and_no_other() {
    let mut caches = Caches::new();
    assert_eq!(
        caches.access_translation(at(BLOCK_A)),
        k::PPU_DERAT_MISS_CYCLES
    );
    assert_eq!(caches.access_translation(at(BLOCK_A + 8)), 0);
    assert_eq!(touch_wait(&mut caches, BLOCK_A + 8), 0);
    assert_eq!(
        touch_wait(&mut caches, BLOCK_B),
        k::PPU_TOUCH_DERAT_MISS_CYCLES
    );
}

#[test]
fn an_access_across_two_lines_waits_for_each_block_the_erat_misses() {
    let cross = k::PPU_DERAT_CROSS_MISS_CYCLES;
    // The access's address, the blocks an access warms first, and the wait.
    let rows: [(u64, &[u64], u64); 5] = [
        (BLOCK_A + 0x7C, &[], k::PPU_DERAT_MISS_CYCLES),
        (BLOCK_B - 4, &[], 2 * cross),
        (BLOCK_B - 4, &[BLOCK_A], cross),
        (BLOCK_B - 4, &[BLOCK_A, BLOCK_B], 0),
        (BLOCK_B - 4, &[BLOCK_B], cross),
    ];
    for (ea, warmed, wait) in rows {
        let mut caches = Caches::new();
        for &block in warmed {
            caches.access_translation(at(block));
        }
        assert_eq!(
            caches.access_translation(at(ea)),
            wait,
            "an access at {ea:#x} after {warmed:#x?}"
        );
    }
}

#[test]
fn an_access_in_a_third_block_of_one_class_evicts_the_less_recently_used_way() {
    let class_stride = (k::PPU_DERAT_CLASSES as u64) << 12;
    let [x, y, z] = [0, 1, 2].map(|i| BLOCK_A + i * class_stride);
    let mut caches = Caches::new();
    for ea in [x, y, x, z] {
        caches.access_translation(at(ea));
    }
    assert_eq!(caches.access_translation(at(x)), 0);
    assert_eq!(caches.access_translation(at(y)), k::PPU_DERAT_MISS_CYCLES);
}

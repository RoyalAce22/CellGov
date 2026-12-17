//! A load or a store fills the data ERAT with the block of its address,
//! so a later touch of that block pays no ERAT miss.
//!
//! The cost of a miss is [`k::PPU_TOUCH_DERAT_MISS_CYCLES`], from the
//! `ppu_issue_touch_page` capture, which the constant's doc describes.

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
fn a_load_fills_the_erat_with_its_block_and_no_other() {
    let mut caches = Caches::new();
    caches.load_queued(0, at(BLOCK_A), false);
    assert_eq!(touch_wait(&mut caches, BLOCK_A + 8), 0);
    assert_eq!(
        touch_wait(&mut caches, BLOCK_B),
        k::PPU_TOUCH_DERAT_MISS_CYCLES
    );
}

#[test]
fn a_store_fills_the_erat_with_its_block_and_no_other() {
    let mut caches = Caches::new();
    caches.store(0, at(BLOCK_A));
    assert_eq!(touch_wait(&mut caches, BLOCK_A + 8), 0);
    assert_eq!(
        touch_wait(&mut caches, BLOCK_B),
        k::PPU_TOUCH_DERAT_MISS_CYCLES
    );
}

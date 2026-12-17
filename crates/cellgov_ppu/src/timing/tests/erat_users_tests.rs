//! Which accesses of one 4 KB block wait for the data ERAT, by the kind of
//! each access: a cache-block instruction or caching-inhibited store, a
//! touch that runs, or a touch that a caching-inhibited page cancels.
//!
//! The rows follow the `ppu_issue_derat_cacheops`,
//! `ppu_issue_derat_inhibited`, `ppu_issue_derat_inhibited_pairs`,
//! `ppu_issue_derat_cancelled_touch` and `ppu_issue_derat_cancelled_mixed`
//! captures, which the docs of [`k::PPU_CACHE_OP_DERAT_MISS_CYCLES`] and
//! [`k::PPU_CANCELLED_TOUCH_DERAT_MISS_CYCLES`] describe.

use super::Caches;
use cellgov_ps3_abi::hw::ppu_issue as k;
use cellgov_ps3_abi::hw::ppu_mmu::SMALL_PAGE_LOG2;

/// An address in a 4 KB block that a fresh model's ERAT does not hold.
const BLOCK: u64 = 0x100_0000;

/// An address in another 4 KB block of the ERAT class of [`BLOCK`].
const OTHER: u64 = BLOCK + ((k::PPU_DERAT_CLASSES as u64) << SMALL_PAGE_LOG2);

#[derive(Clone, Copy, Debug)]
enum Access {
    /// A `dcbz`, `dcbf`, `dcbst` or `icbi`, or a caching-inhibited store.
    Block,
    /// A [`Self::Block`] access of [`OTHER`].
    OtherBlock,
    /// A touch that runs.
    Touch,
    /// A touch that a caching-inhibited page cancels.
    Cancelled,
}

const BLOCK_MISS: u64 = k::PPU_CACHE_OP_DERAT_MISS_CYCLES;
const CANCELLED_MISS: u64 = k::PPU_CANCELLED_TOUCH_DERAT_MISS_CYCLES;

#[test]
fn each_access_of_a_block_waits_for_the_erat_only_when_no_earlier_access_serves_it() {
    use Access::{Block, Cancelled, OtherBlock, Touch};
    // Each row: its name, the accesses of the block in order, and the
    // cycles each waits. Rows are sorted by name.
    let rows: [(&str, &[Access], &[u64]); 9] = [
        (
            "a block access after a block access",
            &[Block, Block],
            &[BLOCK_MISS, 0],
        ),
        (
            "a block access after a cancelled touch",
            &[Cancelled, Block],
            &[CANCELLED_MISS, 0],
        ),
        (
            "a cancelled touch after a block access",
            &[Block, Cancelled],
            &[BLOCK_MISS, 0],
        ),
        (
            "a cancelled touch after a block access that followed a cancelled touch",
            &[Cancelled, Block, Cancelled],
            &[CANCELLED_MISS, 0, 0],
        ),
        (
            "a cancelled touch after a block access to the other way of its class",
            &[Cancelled, OtherBlock, Cancelled],
            &[CANCELLED_MISS, BLOCK_MISS, CANCELLED_MISS],
        ),
        (
            "a cancelled touch after a cancelled touch",
            &[Cancelled, Cancelled],
            &[CANCELLED_MISS, CANCELLED_MISS],
        ),
        (
            "a touch after a block access",
            &[Block, Touch],
            &[BLOCK_MISS, 0],
        ),
        (
            "three cancelled touches",
            &[Cancelled, Cancelled, Cancelled],
            &[CANCELLED_MISS, CANCELLED_MISS, CANCELLED_MISS],
        ),
        (
            "two cancelled touches after a block access",
            &[Block, Cancelled, Cancelled],
            &[BLOCK_MISS, 0, 0],
        ),
    ];
    for (name, accesses, waits) in rows {
        let mut caches = Caches::new();
        let got: Vec<u64> = accesses
            .iter()
            .map(|access| match access {
                Access::Block => caches.block_translation(BLOCK),
                Access::OtherBlock => caches.block_translation(OTHER),
                Access::Touch => caches.touch_translation(BLOCK, Some(BLOCK)),
                Access::Cancelled => caches.touch_translation(BLOCK, None),
            })
            .collect();
        assert_eq!(got, waits, "{name}");
    }
}

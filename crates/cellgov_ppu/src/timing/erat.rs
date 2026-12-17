//! A tag-only model of the PPE's data ERAT, the array that translates
//! the effective address of each data access.
//!
//! [CBE-Handbook p:148 s:6.1.7] The PPE has a 64-entry, 2-way set-associative data ERAT, shared by both threads.
//! [CBE-Handbook p:81 s:4.2.4.1] Each ERAT entry translates an aligned 4 KB area, also for a large page.
//! [CBE-Handbook p:82 s:4.2.4.2] The ERATs replace by a 1-bit least recently used policy.
//! [CBE-Handbook p:81 s:4.2.4.1] An entry belongs to the thread that loaded it, and each entry also records the MSR translation mode it was loaded in.
//! [CBE-Handbook p:82 s:4.2.4.2] `slbia`, `slbie` and `tlbie` invalidate ERAT entries.
//!
//! CellGov keeps one array for each thread, so an entry of the other
//! thread takes no way from a class. The model does not invalidate an
//! entry and does not compare the MSR mode. Every load, store, touch and
//! cache-block instruction loads the array, `icbi` included.
//!
//! An entry that a cancelled touch loads serves a later load or store of
//! its block, and a later touch misses it. In the
//! `ppu_issue_derat_inhibited_pairs` capture, two cancelled touches of one
//! block each wait for the ERAT. A cancelled touch after a store to its
//! block waits for none, and a store after a cancelled touch waits for
//! none. In the `ppu_issue_derat_cancelled_mixed` capture, a cancelled
//! touch, a store and a cancelled touch of one block wait 30 cycles in
//! all, as the first two do, so the store ends the entry's mark.

use cellgov_ps3_abi::hw::ppu_issue as k;
use cellgov_ps3_abi::hw::ppu_mmu::SMALL_PAGE_LOG2;

/// The data ERAT's entries, by the effective 4 KB block each translates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DataErat {
    /// The effective block number each entry holds, by class and way.
    blocks: [[Option<u64>; k::PPU_DERAT_WAYS]; k::PPU_DERAT_CLASSES],
    /// Whether a cancelled touch loaded each entry, by class and way.
    cancelled: [[bool; k::PPU_DERAT_WAYS]; k::PPU_DERAT_CLASSES],
    /// The way of each class that the class used less recently.
    next: [usize; k::PPU_DERAT_CLASSES],
}

impl DataErat {
    pub(crate) fn new() -> Self {
        const {
            assert!(
                k::PPU_DERAT_WAYS == 2,
                "one bit picks the way a miss replaces"
            )
        };
        Self {
            blocks: [[None; k::PPU_DERAT_WAYS]; k::PPU_DERAT_CLASSES],
            cancelled: [[false; k::PPU_DERAT_WAYS]; k::PPU_DERAT_CLASSES],
            next: [0; k::PPU_DERAT_CLASSES],
        }
    }

    /// Whether an entry translates effective address `ea` for a load, a
    /// store, a touch that runs or a cache-block instruction. A miss loads
    /// the translation into the way that its class used less recently.
    pub(crate) fn translate(&mut self, ea: u64) -> bool {
        let (class, way, hit) = self.find(ea);
        self.cancelled[class][way] = false;
        hit
    }

    /// Whether an entry translates effective address `ea` for a cancelled
    /// touch. An entry that a cancelled touch loaded is no hit. A miss
    /// loads the translation as [`Self::translate`] does, and marks the
    /// entry as a cancelled touch's.
    pub(crate) fn translate_cancelled(&mut self, ea: u64) -> bool {
        let (class, way, hit) = self.find(ea);
        let served = hit && !self.cancelled[class][way];
        self.cancelled[class][way] = !served;
        served
    }

    /// The class and the way that hold the block of `ea` after a lookup,
    /// and whether the block was there. A miss puts the block in the way
    /// that its class used less recently. The class then points away from
    /// that way.
    fn find(&mut self, ea: u64) -> (usize, usize, bool) {
        let block = ea >> SMALL_PAGE_LOG2;
        let class = (block % k::PPU_DERAT_CLASSES as u64) as usize;
        let hit = self.blocks[class].iter().position(|&b| b == Some(block));
        let way = hit.unwrap_or(self.next[class]);
        self.blocks[class][way] = Some(block);
        self.next[class] = 1 - way;
        (class, way, hit.is_some())
    }
}

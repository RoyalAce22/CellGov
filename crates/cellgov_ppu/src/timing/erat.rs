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
//! entry and does not compare the MSR mode. Only the cacheable loads and
//! stores and the touches that run load the array. `dcbz`, `dcbf`,
//! `dcbst`, `icbi`, a caching-inhibited load or store, and a touch that
//! a caching-inhibited or guarded page cancels do not.

use cellgov_ps3_abi::hw::ppu_issue as k;
use cellgov_ps3_abi::hw::ppu_mmu::SMALL_PAGE_LOG2;

/// The data ERAT's entries, by the effective 4 KB block each translates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DataErat {
    /// The effective block number each entry holds, by class and way.
    blocks: [[Option<u64>; k::PPU_DERAT_WAYS]; k::PPU_DERAT_CLASSES],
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
            next: [0; k::PPU_DERAT_CLASSES],
        }
    }

    /// Whether an entry translates effective address `ea`. A miss loads
    /// the translation into the way that its class used less recently.
    pub(crate) fn translate(&mut self, ea: u64) -> bool {
        let block = ea >> SMALL_PAGE_LOG2;
        let class = (block % k::PPU_DERAT_CLASSES as u64) as usize;
        let hit = self.blocks[class].iter().position(|&b| b == Some(block));
        let way = hit.unwrap_or(self.next[class]);
        self.blocks[class][way] = Some(block);
        self.next[class] = 1 - way;
        hit.is_some()
    }
}

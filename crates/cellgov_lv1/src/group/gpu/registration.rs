//! The GPU group's registration, its state and the changes an answer
//! carries to it.

use std::collections::BTreeMap;

use cellgov_mem::lanes;
use cellgov_mem::scheme::{HashedSurface, Stamp};

use super::memory::{self, GpuMemoryAllocation};
use super::open::{self, GpuOpen, GpuRegions};
use crate::group::state::StateChange;
use crate::group::table::Group;

/// The GPU group's registration.
#[allow(
    clippy::single_range_in_vec_init,
    reason = "`lanes` is the list of the group's lane ranges, and this group has one range"
)]
pub(crate) const GROUP: Group = Group {
    name: "gpu",
    hypercalls: &[open::HYPERCALLS, memory::HYPERCALLS],
    lanes: &[216..=231],
    hashed_surfaces: &[
        HashedSurface {
            name: "the GPU open that the partition holds",
            source: Some(GPU_OPEN_SOURCE),
            stamp: Stamp::Version(37),
        },
        HashedSurface {
            name: "the regions that the GPU open mapped",
            source: Some(GPU_REGIONS_SOURCE),
            stamp: Stamp::Pending,
        },
        HashedSurface {
            name: "the GPU memory allocations",
            source: Some(GPU_MEMORY_SOURCE),
            stamp: Stamp::Pending,
        },
    ],
};

/// The lane source of the GPU open: object 0 while the partition holds
/// the GPU open.
pub(crate) const GPU_OPEN_SOURCE: u8 = 216;

/// The lane source of the regions that the GPU open mapped: object 0
/// while the partition holds the GPU open.
pub(crate) const GPU_REGIONS_SOURCE: u8 = 217;

/// The lane source of the GPU memory allocations, one object per
/// allocation, keyed by its slot.
pub(crate) const GPU_MEMORY_SOURCE: u8 = 218;

/// The GPU group's state: the GPU open that the partition holds, with its
/// regions, and the partition's GPU memory allocations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GpuState {
    open: Option<(GpuOpen, GpuRegions)>,
    memory: BTreeMap<u32, GpuMemoryAllocation>,
}

impl GpuState {
    /// The GPU open that the partition holds, if any.
    pub fn gpu_open(&self) -> Option<GpuOpen> {
        self.open.map(|(open, _)| open)
    }

    /// The regions that the partition's GPU open mapped, or `None` while
    /// the partition holds no GPU open.
    pub fn regions(&self) -> Option<GpuRegions> {
        self.open.map(|(_, regions)| regions)
    }

    /// The partition's GPU memory allocations, by slot. The slot gives the
    /// memory handle; see [`cellgov_ps3_abi::lv1::gpu::gpu_memory_handle`].
    pub fn memory_allocations(&self) -> &BTreeMap<u32, GpuMemoryAllocation> {
        &self.memory
    }

    pub(crate) fn apply(&mut self, change: GpuChange) {
        match change {
            GpuChange::Opened { open, regions } => self.open = Some((open, regions)),
            GpuChange::MemoryAllocated { slot, allocation } => {
                self.memory.insert(slot, allocation);
            }
        }
    }

    /// The sync-state terms of the GPU open, its regions and the memory
    /// allocations. A state with no open adds no term.
    pub fn sync_term(&self) -> u128 {
        let open = self.open.map_or(0, |(open, regions)| {
            lanes::value_term(GPU_OPEN_SOURCE, 0, &open).wrapping_add(lanes::value_term(
                GPU_REGIONS_SOURCE,
                0,
                &regions,
            ))
        });
        self.memory.iter().fold(open, |sum, (&slot, allocation)| {
            sum.wrapping_add(lanes::value_term(
                GPU_MEMORY_SOURCE,
                u64::from(slot),
                allocation,
            ))
        })
    }
}

/// A change to the GPU group's state that an answer carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuChange {
    /// The call opened the GPU for the partition.
    Opened {
        /// The open.
        open: GpuOpen,
        /// The regions that lv1 mapped for the open.
        regions: GpuRegions,
    },
    /// The call allocated GPU memory.
    MemoryAllocated {
        /// The slot that the allocation took.
        slot: u32,
        /// The allocation.
        allocation: GpuMemoryAllocation,
    },
}

impl From<GpuChange> for StateChange {
    fn from(change: GpuChange) -> Self {
        StateChange::Gpu(Box::new(change))
    }
}

#[cfg(test)]
#[path = "tests/open_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/memory_hash_tests.rs"]
mod memory_hash_tests;

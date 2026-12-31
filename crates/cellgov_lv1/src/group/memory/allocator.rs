//! The partition's region allocator: the address and the counter value
//! that lv1's region function gives a new region.
//!
//! lv1 inserts each region address in one set for the partition, and an
//! address that the set holds is taken; see
//! [`cellgov_ps3_abi::lv1::memory`]. These regions take their address
//! from the counter, and CellGov holds each of them:
//! - an allocated memory region;
//! - a page table mapping;
//! - a logical SPE's area and shadow page;
//! - a device MMIO mapping;
//! - each of the four regions of the GPU open;
//! - the region of a mapped GPU device.
//!
//! The set also holds these regions, which CellGov does not hold:
//! - The region at address 0 that the function's fixed path inserts. A
//!   counter address holds an exponent of 12 or more in bits 42 to 47,
//!   so it never equals 0.
//! - The regions that lv1 made before the partition's kernel started,
//!   with the counter values below the boot value. No source gives their
//!   sizes, so CellGov refuses a counter value whose address field holds
//!   one of those values.
//!
//! A `destruct_logical_spe` call leaves the SPE's area and shadow address
//! in lv1's set. lv1 takes each one out when a later reclaim destroys the
//! region. CellGov does not model the reclaim, so it does not know whether
//! the set still holds the address, and it refuses a counter value whose
//! address is one of them.
//!
//! Each call that creates a region draws from one [`CounterDraw`], so
//! every such call shares the counter and its value at the partition's
//! start.
//!
//! Facts: `topic:lv1.memory.region_function`, `topic:lv1.memory.region_teardown`,
//! `topic:lv1.spe.id_reuse_after_a_destruct`, `topic:lv1.gpu.open_regions`,
//! `topic:lv1.gpu.device_table`.

use std::collections::BTreeSet;

use cellgov_ps3_abi::lv1::memory::{
    game_os_region_counter_at_boot, region_address, region_counter_values,
};

use super::region::MemoryState;
use crate::group::gpu::GpuRegions;
use crate::group::state::GroupStates;

/// The logical partition addresses of the counter regions that CellGov
/// holds for the partition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HeldRegions {
    /// The address of each region that lv1's set holds.
    held: BTreeSet<u64>,
    /// The area and shadow addresses of destroyed logical SPEs. lv1's set
    /// holds each one until a reclaim destroys the region.
    ///
    /// Facts: `topic:lv1.memory.region_teardown`.
    destroyed: BTreeSet<u64>,
}

impl HeldRegions {
    /// The addresses of each region kind in `groups` that lv1's set holds,
    /// and the addresses of the destroyed logical SPEs.
    pub(crate) fn of(groups: &GroupStates) -> Self {
        let memory = groups.memory();
        let allocated = memory.regions().regions().iter().map(|r| r.lpar_address);
        let tables = memory.spaces().spaces().iter().filter_map(|s| s.mapping);
        let spe = groups.spe().spes();
        let spes = spe.spes().values().flat_map(|spe| [spe.area, spe.shadow]);
        let mmio = groups.device_bus().mmio_mappings().map(|m| m.lpar_address);
        let gpu = groups.gpu().regions().into_iter();
        let gpu = gpu.flat_map(GpuRegions::addresses);
        let devices = groups.gpu().device_regions().values();
        let devices = devices.map(|region| region.lpar_address);
        let destroyed = spe
            .destroyed()
            .values()
            .flat_map(|spe| [spe.area, spe.shadow])
            .collect();
        Self {
            held: allocated
                .chain(tables)
                .chain(spes)
                .chain(mmio)
                .chain(gpu)
                .chain(devices)
                .collect(),
            destroyed,
        }
    }

    fn holds(&self, address: u64) -> bool {
        self.held.contains(&address)
    }

    fn is_destroyed(&self, address: u64) -> bool {
        self.destroyed.contains(&address)
    }

    fn len(&self) -> u64 {
        self.held.len() as u64
    }
}

/// The address that the region function gives and the counter value that
/// the region took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Placement {
    /// The region's logical partition address.
    pub(crate) address: u64,
    /// The counter value of the last attempt. The counter's next value is
    /// one more.
    pub(crate) counter: u64,
}

/// Why CellGov gives no address for a region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoPlacement {
    /// The size is above `REGION_SIZE_MAX`. lv1 fails the call, and no
    /// image read gives the status of the hypercall.
    TooLarge,
    /// An attempt's address field holds a counter value below the boot
    /// value, and a region of an unknown size may hold that address.
    BootRegion,
    /// Each address of the size is taken. lv1 fails the call, and no
    /// image read gives the status of the hypercall.
    EveryAddressTaken,
    /// An attempt's address is the area or shadow address of a destroyed
    /// logical SPE. lv1's set holds it until a reclaim that CellGov does
    /// not model.
    DestroyedSpeRegion,
}

impl NoPlacement {
    /// The refusal text.
    pub(crate) const fn what(self) -> &'static str {
        match self {
            Self::TooLarge => {
                "a region larger than 2^42 bytes, for which no read gives lv1's hypercall status"
            }
            Self::BootRegion => {
                "a region whose wrapped counter value a region that lv1 made before the kernel's \
                 first allocation may hold"
            }
            Self::EveryAddressTaken => {
                "a region whose every address the partition's regions hold, for which no read \
                 gives lv1's hypercall status"
            }
            Self::DestroyedSpeRegion => {
                "a region at the address of a destroyed logical SPE's region, which lv1 holds \
                 until a reclaim that CellGov does not model"
            }
        }
    }
}

/// The partition's region counter as one hypercall draws values from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CounterDraw {
    /// The counter value of the next region's first attempt.
    next: u64,
    /// The counter's value at the partition's start.
    boot: u64,
}

impl CounterDraw {
    /// The draw from the counter in `memory` at `firmware`, or `None` when
    /// no source gives the counter's value at the partition's start.
    ///
    /// Until a region takes a value, the counter holds its value at the
    /// partition's start. This is the firmware's boot value.
    pub(crate) fn of(memory: &MemoryState, firmware: &str) -> Option<Self> {
        let boot = game_os_region_counter_at_boot(firmware)?;
        Some(Self {
            next: memory.next_counter().unwrap_or(boot),
            boot,
        })
    }

    /// The placement of a region of `size` bytes from the draw's next
    /// value. The draw then moves past the value that the region took.
    ///
    /// # Errors
    ///
    /// Returns the [`NoPlacement`] reason, and the draw stays as it was.
    pub(crate) fn place(
        &mut self,
        size: u64,
        held: &HeldRegions,
    ) -> Result<Placement, NoPlacement> {
        let placement = place(size, self.next, self.boot, held)?;
        self.next = placement.counter.wrapping_add(1);
        Ok(placement)
    }
}

/// The address and counter value that lv1's region function gives a
/// region of `size` bytes, from the counter value `first`.
///
/// `boot` is the counter's value at the partition's start. Each
/// attempt takes the next counter value, and an address in `held` is
/// taken. The loop makes at most `held.len() + 1` attempts:
/// - Attempts below the count of counter values give distinct
///   addresses, and `held` holds at most `held.len()` of them.
/// - When that count is `held.len()` or less, the loop makes as many
///   attempts as lv1, and `held` can hold every address.
///
/// # Errors
///
/// Returns the [`NoPlacement`] reason. With a `boot` above 0, a run
/// through every counter value meets a value below `boot` first. So only
/// a `boot` of 0 gives [`NoPlacement::EveryAddressTaken`].
fn place(size: u64, first: u64, boot: u64, held: &HeldRegions) -> Result<Placement, NoPlacement> {
    let Some(values) = region_counter_values(size) else {
        return Err(NoPlacement::TooLarge);
    };
    for attempt in 0..values.min(held.len().saturating_add(1)) {
        let counter = first.wrapping_add(attempt);
        if counter & (values - 1) < boot {
            return Err(NoPlacement::BootRegion);
        }
        let Some(address) = region_address(size, counter) else {
            return Err(NoPlacement::TooLarge);
        };
        if held.is_destroyed(address) {
            return Err(NoPlacement::DestroyedSpeRegion);
        }
        if !held.holds(address) {
            return Ok(Placement { address, counter });
        }
    }
    Err(NoPlacement::EveryAddressTaken)
}

#[cfg(test)]
#[path = "tests/allocator_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/allocator_destroyed_tests.rs"]
mod destroyed_tests;

#[cfg(test)]
#[path = "tests/allocator_handler_tests.rs"]
mod handler_tests;

#[cfg(test)]
#[path = "tests/allocator_draw_tests.rs"]
mod draw_tests;

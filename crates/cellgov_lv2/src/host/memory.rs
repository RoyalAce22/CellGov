//! Dispatches user memory allocation and memory container syscalls.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv2::memory::{page_size, USER_MEMORY_TOTAL};
use cellgov_ps3_abi::lv2::{errno, syscall};

use crate::dispatch::Lv2Dispatch;
use crate::host::Lv2Host;
use cellgov_time::GuestTicks;

/// A memory container: its size and the part of it SPU thread groups and
/// allocations hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::host) struct MemoryContainer {
    /// The size the create asked for, rounded down to the 1 MiB granule.
    pub(in crate::host) size: u64,
    /// Bytes that allocations and SPU thread groups hold.
    pub(in crate::host) taken: u64,
    /// Records whether syscall 324 created the container. Syscall 342 refuses containers from syscall 324.
    ///
    /// Facts: `lv2.memory.container_324_destroy`.
    pub(in crate::host) from_324: bool,
}

impl MemoryContainer {
    /// An empty container of `size` bytes; `from_324` names the create
    /// that minted it.
    pub(in crate::host) fn with_size(size: u64, from_324: bool) -> Self {
        Self {
            size,
            taken: 0,
            from_324,
        }
    }

    /// Whether `bytes` more fit the container.
    pub(in crate::host) fn has_room(&self, bytes: u64) -> bool {
        self.size.saturating_sub(self.taken) >= bytes
    }
}

impl LaneValue for MemoryContainer {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.size);
        lanes.lane(2, 0, self.taken);
        lanes.lane(3, 0, u64::from(self.from_324));
    }
}

/// A block `sys_memory_allocate` or `sys_memory_allocate_from_container`
/// handed out and no `sys_memory_free` returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::host) struct MemoryBlock {
    pub(in crate::host) size: u32,
    /// The container the block came from; `None` for the process's own
    /// user memory.
    pub(in crate::host) container: Option<u32>,
}

impl LaneValue for MemoryBlock {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.size));
        lanes.lane(2, 0, self.container.map_or(0, |c| u64::from(c) + 1));
    }
}

impl Lv2Host {
    /// Reports [`Self::user_memory_total`] minus the bytes in live blocks outside containers.
    ///
    /// Facts: `lv2.memory.available_allocations`, `lv2.memory.available_containers`.
    pub(in crate::host) fn user_memory_available(&self) -> u32 {
        let blocks: u64 = self
            .state
            .memory_blocks
            .values()
            .filter(|b| b.container.is_none())
            .map(|b| u64::from(b.size))
            .sum();
        let held = u32::try_from(blocks).unwrap_or(u32::MAX);
        self.user_memory_total().saturating_sub(held)
    }

    /// Total user memory equals [`USER_MEMORY_TOTAL`] minus the full size of each live
    /// container.
    ///
    /// Facts: `lv2.memory.total_containers`.
    pub(in crate::host) fn user_memory_total(&self) -> u32 {
        let containers: u64 = self.state.memory_containers.values().map(|c| c.size).sum();
        let held = u32::try_from(containers).unwrap_or(u32::MAX);
        USER_MEMORY_TOTAL.saturating_sub(held)
    }

    /// Tries the allocation cursor first. If the block cannot fit there, scans live blocks for the lowest aligned free range.
    fn place_memory_block(&self, size: u32, align: u32) -> Option<u32> {
        let region_end = self
            .derived
            .mem_alloc_base
            .saturating_add(USER_MEMORY_TOTAL);
        let in_region = self.derived.mem_alloc_base..region_end;
        let fits = |start: u32| start.checked_add(size).filter(|&end| end <= region_end);
        let align_up = |at: u32| at.checked_add(align - 1).map(|p| p & !(align - 1));
        if let Some(start) = align_up(self.state.mem_alloc_ptr) {
            if fits(start).is_some() {
                return Some(start);
            }
        }
        let mut cursor = self.derived.mem_alloc_base;
        for (addr, block) in self
            .state
            .memory_blocks
            .iter()
            .filter(|&(addr, _)| in_region.contains(&addr))
        {
            let start = align_up(cursor)?;
            if fits(start).is_some_and(|end| end <= addr) {
                return Some(start);
            }
            cursor = cursor.max(addr.saturating_add(block.size));
        }
        let start = align_up(cursor)?;
        fits(start).map(|_| start)
    }

    /// Records a block at `addr` and, for a block in the user region,
    /// moves the cursor past it.
    fn commit_memory_block(&mut self, addr: u32, size: u32, container: Option<u32>) {
        self.state
            .memory_blocks
            .insert(addr, MemoryBlock { size, container });
        let region_end = self
            .derived
            .mem_alloc_base
            .saturating_add(USER_MEMORY_TOTAL);
        let end = addr.saturating_add(size);
        if end <= region_end && end > self.state.mem_alloc_ptr {
            self.state.mem_alloc_ptr = end;
        }
    }

    /// Find the lowest free range for `size` bytes in process `pid`'s 1 MiB-page area.
    /// The first allocation uses the base of a new area. The process keeps the area after it frees its last block.
    ///
    /// Facts: `lv2.memory.page_1m_first_block`, `lv2.memory.page_1m_next_block`, `lv2.memory.page_1m_reuses_block`, `lv2.memory.page_1m_area_exclusion`.
    fn place_large_page_block(&self, pid: u32, size: u32) -> Option<(u32, bool)> {
        let granule = u32::try_from(cellgov_ps3_abi::lv2::memory::VM_AREA_GRANULE).ok()?;
        if size > granule {
            return None;
        }
        let (area, new) = match self.state.large_page_areas.get(pid) {
            Some(&area) => (area, false),
            None => (self.free_area_base(pid, granule)?, true),
        };
        let area_end = area.checked_add(granule)?;
        let mut cursor = area;
        for (addr, block) in self
            .state
            .memory_blocks
            .iter()
            .filter(|&(addr, _)| (area..area_end).contains(&addr))
        {
            if cursor.checked_add(size)? <= addr {
                break;
            }
            cursor = cursor.max(addr.saturating_add(block.size));
        }
        (cursor.checked_add(size)? <= area_end).then_some((cursor, new))
    }

    /// Allocate a block with the page size in `flags` and write its base to `alloc_addr_ptr`.
    /// A 1 MiB-page block uses the process's 1 MiB-page area. An absent page size selects 1 MiB.
    /// A 64 KiB-page block uses CellGov's user region above the image. See
    /// [`Self::place_memory_block`] for placement.
    /// For a 64 KiB-page block, the console's base differs, and the console reuses a freed base
    /// at once.
    ///
    /// # Errors
    ///
    /// The checks run in this order:
    ///
    /// - `CELL_EINVAL` for a page-size field other than zero, 64 KiB or 1 MiB.
    ///   No capture orders this check against a size that is too large. CellGov puts it first.
    /// - `CELL_ENOMEM` in these cases:
    ///   - `size` does not fit in `u32`.
    ///   - `size` exceeds available user memory.
    ///   - No free range fits the block.
    /// - `CELL_EALIGN` if the size is zero or is not a multiple of the page size.
    /// - `CELL_EFAULT` if `alloc_addr_ptr` is null. The host takes no memory.
    ///
    /// Facts: `lv2.memory.default_page`, `lv2.memory.allocate_size_order`, `lv2.memory.allocate_alignment`.
    pub(super) fn dispatch_memory_allocate(
        &mut self,
        size: u64,
        flags: u64,
        alloc_addr_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(align) = page_size::accepted_granule(flags) else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        let Ok(size) = u32::try_from(size) else {
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        };
        if size > self.user_memory_available() {
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        }
        let pid = self.state.processes.process_of_unit(requester);
        let placed = if align == page_size::GRANULE_1M {
            self.place_large_page_block(pid, size)
        } else {
            self.place_memory_block(size, align)
                .map(|addr| (addr, false))
        };
        let Some((addr, new_area)) = placed else {
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        };
        if size == 0 || !size.is_multiple_of(align) {
            return Lv2Dispatch::immediate(errno::CELL_EALIGN.into());
        }
        if let Some(d) = self.efault_if_null(&[alloc_addr_ptr]) {
            return d;
        }
        if new_area {
            self.state.large_page_areas.insert(pid, addr);
            self.derived.pending_area_installs.push((
                u64::from(addr),
                cellgov_ps3_abi::lv2::memory::VM_AREA_GRANULE as usize,
            ));
        }
        self.commit_memory_block(addr, size, None);
        self.immediate_write_u32(addr, alloc_addr_ptr, requester, tick)
    }

    /// Allocates a block from the container with ID `cid`.
    /// The charge reduces the memory available to an SPU thread group in that container.
    ///
    /// # Errors
    ///
    /// The checks run in this order:
    ///
    /// - `CELL_ESRCH` for an unknown container id.
    /// - `CELL_EINVAL` for `flags` other than zero, 64 KiB (0x200) or 1 MiB (0x400).
    /// - `CELL_EALIGN` if the size is zero or is not a multiple of the page size.
    /// - `CELL_ENOMEM` in these cases:
    ///   - The container lacks capacity.
    ///   - `size` does not fit in `u32`.
    ///   - No free range fits the block.
    /// - `CELL_EFAULT` if `alloc_addr_ptr` is null.
    ///
    /// Facts: `lv2.memory.container_spu_contention`.
    pub(super) fn dispatch_memory_allocate_from_container(
        &mut self,
        size: u64,
        cid: u32,
        flags: u64,
        alloc_addr_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(container) = self.state.memory_containers.get(cid).copied() else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        let align: u32 = match flags {
            0 | page_size::FLAG_1M => page_size::GRANULE_1M,
            page_size::FLAG_64K => page_size::GRANULE_64K,
            _ => return Lv2Dispatch::immediate(errno::CELL_EINVAL.into()),
        };
        if size == 0 || !size.is_multiple_of(u64::from(align)) {
            return Lv2Dispatch::immediate(errno::CELL_EALIGN.into());
        }
        if !container.has_room(size) {
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        }
        let Ok(size) = u32::try_from(size) else {
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        };
        let Some(addr) = self.place_memory_block(size, align) else {
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        };
        if let Some(d) = self.efault_if_null(&[alloc_addr_ptr]) {
            return d;
        }
        self.commit_memory_block(addr, size, Some(cid));
        if let Some(mut c) = self.state.memory_containers.get_mut(cid) {
            c.taken += u64::from(size);
        }
        self.immediate_write_u32(addr, alloc_addr_ptr, requester, tick)
    }

    /// Return the block at `addr` to user memory or to its container.
    ///
    /// # Errors
    ///
    /// `CELL_EINVAL` if `addr` is not the base of a live block.
    /// Evidence from `lv2_memory_free_container`.
    pub(super) fn dispatch_memory_free(&mut self, addr: u32) -> Lv2Dispatch {
        let Some(block) = self.state.memory_blocks.remove(addr) else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        if let Some(cid) = block.container {
            if let Some(mut c) = self.state.memory_containers.get_mut(cid) {
                c.taken = c.taken.saturating_sub(u64::from(block.size));
            }
        }
        Lv2Dispatch::immediate(0)
    }

    /// Remove an unused container from syscall 341.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` if the container ID does not fit in `u32`.
    /// - `CELL_ESRCH` for a missing container or a container from syscall 324.
    /// - `CELL_EBUSY` if an allocation or SPU thread group holds memory from the container.
    ///   The capture shows only the allocation. The thread group case is CellGov's reading.
    ///
    /// Facts: `lv2.memory.container_324_destroy`, `lv2.memory.container_busy_allocation`.
    pub(super) fn dispatch_memory_container_destroy(&mut self, args: [u64; 8]) -> Lv2Dispatch {
        let Some([cid]) =
            self.narrow_u32_args(syscall::MEMORY_CONTAINER_DESTROY, [("cid", args[0])])
        else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        match self.state.memory_containers.get(cid) {
            None => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Some(c) if c.from_324 => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Some(c) if c.taken != 0 => {
                let mut blocks = self.state.memory_blocks.values();
                let by_block = blocks.any(|block| block.container == Some(cid));
                drop(blocks);
                if !by_block {
                    self.assume(Gap::not_modelled(
                        System::Lv2,
                        "the destroy of a container that an SPU thread group uses",
                    ));
                }
                Lv2Dispatch::immediate(errno::CELL_EBUSY.into())
            }
            Some(_) => {
                self.state.memory_containers.remove(cid);
                Lv2Dispatch::immediate(0)
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/memory_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/memory_container_tests.rs"]
mod container_tests;

#[cfg(test)]
#[path = "tests/memory_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/user_memory_console_tests.rs"]
mod user_memory_console_tests;

#[cfg(test)]
#[path = "tests/memory_free_tests.rs"]
mod free_tests;

#[cfg(test)]
#[path = "tests/memory_1m_area_console_tests.rs"]
mod memory_1m_area_console_tests;

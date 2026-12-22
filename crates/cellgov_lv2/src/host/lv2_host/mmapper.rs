//! Allocates guest memory addresses and kernel IDs and provides RSX setup for synthetic scenarios.

use crate::host::rsx::SysRsxContext;

use super::model::Lv2Host;

impl Lv2Host {
    /// Sets the base for guest memory allocation.
    ///
    /// Set the cursor after you load an ELF. Use the first 64 KiB-aligned address
    /// above its highest `PT_LOAD` segment. The default cursor can overlap the image.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `base`:
    ///
    /// - is not 64 KiB-aligned;
    /// - is below `0x0001_0000`;
    /// - is at or above `Self::SYS_RSX_MEM_BASE`.
    pub fn set_mem_alloc_base(&mut self, base: u32) {
        debug_assert!(
            base & 0xFFFF == 0,
            "mem_alloc_base must be 64 KiB aligned, got {base:#x}",
        );
        debug_assert!(
            base >= 0x0001_0000,
            "mem_alloc_base must sit at or above the PS3 user-memory floor (0x0001_0000), got {base:#x}",
        );
        debug_assert!(
            base < Self::SYS_RSX_MEM_BASE,
            "mem_alloc_base must sit below SYS_RSX_MEM_BASE ({:#x}), got {base:#x}",
            Self::SYS_RSX_MEM_BASE,
        );
        self.state.mem_alloc_ptr = base;
        self.derived.mem_alloc_base = base;
    }

    /// sys_rsx host context.
    #[inline]
    pub fn sys_rsx_context(&self) -> &SysRsxContext {
        &self.state.rsx_context
    }

    /// Seed an RSX I/O mapping for a synthetic scenario.
    /// This hook skips the checks in `dispatch_sys_rsx_context_iomap`.
    pub fn seed_rsx_iomap(&mut self, io: u32, ea: u32, size: u32) {
        self.state.rsx_context.iomap_io = io;
        self.state.rsx_context.iomap_ea = ea;
        self.state.rsx_context.iomap_size = size;
    }

    /// Seed an RSX control block for a synthetic scenario.
    /// The caller maps the block at `base`. The label base remains in use until the host
    /// publishes a reports base.
    pub fn seed_rsx_window(&mut self, base: u32) {
        self.state.rsx_context.dma_control_addr = base;
    }

    /// Lets `sys_rsx_context_attribute` resolve a synthetic context without an allocation syscall.
    pub fn seed_rsx_context_allocated(&mut self, context_id: u32) {
        self.state.rsx_context.allocated = true;
        self.state.rsx_context.context_id = context_id;
    }

    /// Allocate an id of `class` for the process that owns `requester`.
    /// If the process already holds [`MAX_LIVE_IDS`] IDs, this returns `None`.
    /// The caller returns `CELL_EAGAIN`.
    ///
    /// [`MAX_LIVE_IDS`]: cellgov_ps3_abi::lv2::kernel_id::MAX_LIVE_IDS
    pub(in crate::host) fn alloc_id(
        &mut self,
        requester: cellgov_event::UnitId,
        class: u32,
    ) -> Option<u32> {
        let pid = self.state.processes.process_of_unit(requester);
        self.state.kernel_ids.alloc(pid, class)
    }

    /// Pass an ID from [`Self::alloc_id`] after you remove its object.
    /// An unknown ID is an invariant break.
    pub(in crate::host) fn release_id(&mut self, id: u32) {
        if !self.state.kernel_ids.release(id) {
            self.log_invariant_break(
                "kernel_ids.release_unknown",
                format_args!("released kernel id {id:#x} that the slot table does not hold"),
            );
        }
    }

    /// Allocate a container id in the range of syscall 324 or 341.
    /// Live containers reserve their serials across both ranges.
    pub(in crate::host) fn alloc_container_id(&mut self, from_324: bool) -> u32 {
        use cellgov_ps3_abi::lv2::kernel_id::{
            MEMORY_CONTAINER_324_BASE, MEMORY_CONTAINER_BASE, MEMORY_CONTAINER_SERIAL_MASK,
        };
        let base = if from_324 {
            MEMORY_CONTAINER_324_BASE
        } else {
            MEMORY_CONTAINER_BASE
        };
        loop {
            let serial = self.state.next_container_serial & MEMORY_CONTAINER_SERIAL_MASK;
            self.state.next_container_serial = (serial + 1) & MEMORY_CONTAINER_SERIAL_MASK;
            let held = |b: u32| self.state.memory_containers.contains_key(b | serial);
            if !held(MEMORY_CONTAINER_BASE) && !held(MEMORY_CONTAINER_324_BASE) {
                return base | serial;
            }
        }
    }

    /// [`Self::mmapper_alloc_aligned`] at the granule alignment.
    #[cfg(test)]
    pub(in crate::host) fn mmapper_alloc(&mut self, pid: u32, size: u32, page: u32) -> Option<u32> {
        self.mmapper_alloc_aligned(
            pid,
            size,
            page,
            cellgov_ps3_abi::lv2::memory::VM_AREA_GRANULE,
        )
    }

    /// Reserve the lowest aligned range available to process `pid` and return its base.
    /// The allocator rounds `size` up to a 256 MiB granule. Use a power of two for
    /// `alignment`. The minimum effective alignment is one granule. The area
    /// records `page` as its page size.
    ///
    /// See [`Self::free_area_base`] for ranges that the search excludes across processes.
    /// Returns `None` in these cases:
    ///
    /// - `size` is zero.
    /// - The rounded size does not fit in `u32`.
    /// - No free range fits.
    ///
    /// Facts: `lv2.mmapper.freed_area_reuse`, `lv2.mmapper.area_alignment`, `lv2.mmapper.first_area`.
    pub(in crate::host) fn mmapper_alloc_aligned(
        &mut self,
        pid: u32,
        size: u32,
        page: u32,
        alignment: u64,
    ) -> Option<u32> {
        if size == 0 {
            return None;
        }
        let granule = u32::try_from(cellgov_ps3_abi::lv2::memory::VM_AREA_GRANULE).ok()?;
        let rounded = size.checked_add(granule - 1)? & !(granule - 1);
        let base = self.free_area_base_aligned(pid, rounded, alignment)?;
        self.state.mmapper_areas.insert(
            (pid, base),
            crate::host::mmapper::MmapperArea {
                size: rounded,
                page,
            },
        );
        Some(base)
    }

    /// Find the lowest free base for `rounded` bytes in the mmapper region.
    /// Pass `rounded` as a multiple of the area granule.
    /// The search excludes the following ranges:
    ///
    /// - Address areas of process `pid`.
    /// - Every process's 1 MiB-page areas, since the block table uses address keys without a
    ///   pid.
    /// - The granule of an open RSX context window.
    ///
    /// Facts: `lv2.mmapper.rsx_window_exclusion`, `lv2.mmapper.rsx_window_placement`, `lv2.memory.page_1m_area_exclusion`.
    pub(in crate::host) fn free_area_base(&self, pid: u32, rounded: u32) -> Option<u32> {
        self.free_area_base_aligned(pid, rounded, cellgov_ps3_abi::lv2::memory::VM_AREA_GRANULE)
    }

    /// [`Self::free_area_base`] with the base a multiple of `alignment`.
    fn free_area_base_aligned(&self, pid: u32, rounded: u32, alignment: u64) -> Option<u32> {
        use cellgov_ps3_abi::lv2::rsx::region;
        let granule = cellgov_ps3_abi::lv2::memory::VM_AREA_GRANULE;
        let window = self.state.rsx_context.control_slot(0).map(|start| {
            let start = u64::from(start);
            (start, start + u64::from(region::CONTEXT_RESERVATION))
        });
        let overlaps =
            |base: u64, start: u64, end: u64| base < end && base + u64::from(rounded) > start;
        let mut base = u64::from(Self::MMAPPER_REGION_START);
        loop {
            base = base.next_multiple_of(alignment.max(granule));
            let aligned = base;
            for (area_base, area) in self.mmapper_areas_of(pid) {
                if u64::from(area_base) >= base + u64::from(rounded) {
                    break;
                }
                base = base.max(u64::from(area_base) + u64::from(area.size));
            }
            if base != aligned {
                continue;
            }
            if let Some((_, &held)) = self
                .state
                .large_page_areas
                .iter()
                .find(|&(_, &held)| overlaps(base, u64::from(held), u64::from(held) + granule))
            {
                base = u64::from(held) + granule;
                continue;
            }
            if let Some((_, end)) = window.filter(|&(start, end)| overlaps(base, start, end)) {
                base = end.next_multiple_of(granule);
                continue;
            }
            break;
        }
        if base + u64::from(rounded) > u64::from(Self::MMAPPER_REGION_END) {
            return None;
        }
        u32::try_from(base).ok()
    }

    /// Process `pid`'s areas, by base.
    pub(in crate::host) fn mmapper_areas_of(
        &self,
        pid: u32,
    ) -> impl Iterator<Item = (u32, &crate::host::mmapper::MmapperArea)> + '_ {
        self.state
            .mmapper_areas
            .iter()
            .filter(move |&((p, _), _)| p == pid)
            .map(|((_, base), area)| (base, area))
    }

    /// Process `pid`'s windows, by base.
    pub(in crate::host) fn mmapper_windows_of(
        &self,
        pid: u32,
    ) -> impl Iterator<Item = (u32, &crate::host::mmapper::MmapperWindow)> + '_ {
        self.state
            .mmapper_windows
            .iter()
            .filter(move |&((p, _), _)| p == pid)
            .map(|((_, base), window)| (base, window))
    }

    /// Release the areas and windows of the exited process `pid`.
    /// The runtime drains `released_process_windows` to remove the mappings. Each segment
    /// retains its bytes.
    pub(in crate::host) fn release_process_mmapper(&mut self, pid: u32) {
        let released: Vec<crate::host::mmapper::PendingRegionRemoval> = self
            .mmapper_windows_of(pid)
            .map(|(base, w)| crate::host::mmapper::PendingRegionRemoval {
                addr: u64::from(base),
                size: w.size as usize,
                mem_id: w.mem_id,
                ipc_key: self.ipc_key_of_mem_id(w.mem_id),
            })
            .collect();
        self.derived.released_process_windows.extend(released);
        self.state.mmapper_areas.retain(|(p, _), _| p != pid);
        self.state.large_page_areas.remove(pid);
        self.state.mmapper_windows.retain(|(p, _), _| p != pid);
        self.obs.system_ipc_mappings.retain(|&(p, _), _| p != pid);
    }

    /// Find the first available range of `size` bytes for process `pid` at alignment `align`.
    /// The search rounds `hint` up to `align` after it clamps `hint` to the region's lower bound.
    /// The range must end at or below both `limit` and the region's upper bound.
    /// The alignment must be a nonzero power of two.
    /// The search also checks the committed layout because loader regions have no window-table
    /// entry.
    /// Returns `None` if no range fits. The caller returns `CELL_ENOMEM`.
    ///
    /// Facts: `lv2.mmapper.search_next_range`.
    pub(in crate::host) fn mmapper_search_free_range(
        &self,
        pid: u32,
        hint: u32,
        size: u32,
        align: u32,
        limit: u32,
        rt: &dyn crate::host::Lv2Runtime,
    ) -> Option<u32> {
        debug_assert!(
            align.is_power_of_two(),
            "mmapper align must be a power of two"
        );
        debug_assert!(align != 0, "mmapper align must be non-zero");
        if size == 0 {
            return None;
        }
        let align_mask = align - 1;
        let hint_clamped = hint.max(Self::MMAPPER_REGION_START);
        let mut candidate = hint_clamped.checked_add(align_mask)? & !align_mask;
        loop {
            let end = candidate.checked_add(size)?;
            if end > Self::MMAPPER_REGION_END || end > limit {
                return None;
            }
            let ledger_skip_to = self
                .mmapper_window_ends_below(pid, end)
                .filter(|&prior_end| prior_end > candidate)
                .max();
            let committed_skip_to = rt
                .committed_overlap_end(u64::from(candidate), u64::from(size))
                .map(|e| u32::try_from(e).unwrap_or(u32::MAX));
            debug_assert!(
                committed_skip_to.is_none_or(|e| e > candidate),
                "committed_overlap_end({candidate:#x}, {size:#x}) answered \
                 {committed_skip_to:?}, which does not lie past the window it \
                 claims to overlap",
            );
            // Each conflicting range ends above the candidate, so every retry advances.
            match ledger_skip_to
                .into_iter()
                .chain(committed_skip_to.filter(|&e| e > candidate))
                .max()
            {
                Some(skip_to) => {
                    candidate = skip_to.checked_add(align_mask)? & !align_mask;
                }
                None => return Some(candidate),
            }
        }
    }

    /// Searches the address areas of `pid` in base order.
    pub(in crate::host) fn mmapper_area_of(
        &self,
        pid: u32,
        addr: u64,
    ) -> Option<(u32, crate::host::mmapper::MmapperArea)> {
        let addr = u32::try_from(addr).ok()?;
        self.mmapper_areas_of(pid)
            .filter(|&(base, _)| base <= addr)
            .last()
            .filter(|&(base, area)| u64::from(addr) < u64::from(base) + u64::from(area.size))
            .map(|(base, &area)| (base, area))
    }

    /// Return the ends of all windows of process `pid` that start below `end`.
    /// A later window can start inside a record left by a refused runtime install.
    /// The search can therefore check every window of `pid`.
    /// An end above `u32::MAX` counts as `u32::MAX`.
    pub(in crate::host) fn mmapper_window_ends_below(
        &self,
        pid: u32,
        end: u32,
    ) -> impl Iterator<Item = u32> + '_ {
        self.mmapper_windows_of(pid)
            .take_while(move |&(start, _)| start < end)
            .map(|(start, w)| start.saturating_add(w.size))
    }

    /// Record a window that syscall 334 or 337 maps for process `pid`.
    /// Enqueue the matching `PendingRegionInstall` in the same dispatch.
    pub(in crate::host) fn mmapper_window_insert(
        &mut self,
        pid: u32,
        addr: u32,
        size: u32,
        mem_id: u32,
    ) {
        let prior = self.state.mmapper_windows.insert(
            (pid, addr),
            crate::host::mmapper::MmapperWindow { mem_id, size },
        );
        debug_assert!(
            prior.is_none(),
            "mmapper window: pid {pid:#x} addr {addr:#x} already recorded ({prior:?})",
        );
    }

    /// A window in any process can keep the segment busy. A refused syscall 337 can also keep it busy.
    pub(in crate::host) fn mmapper_segment_busy(
        &self,
        mem_id: u32,
        handle: crate::host::mmapper::MmapperHandle,
    ) -> bool {
        handle.stuck_maps != 0
            || self
                .state
                .mmapper_windows
                .values()
                .any(|w| w.mem_id == mem_id)
    }

    /// An area stays busy while a window of `pid` starts inside it.
    pub(in crate::host) fn mmapper_area_busy(
        &self,
        pid: u32,
        base: u32,
        area: crate::host::mmapper::MmapperArea,
    ) -> bool {
        let end = u64::from(base) + u64::from(area.size);
        self.mmapper_windows_of(pid)
            .any(|(start, _)| start >= base && u64::from(start) < end)
    }

    /// `ipc_key -> mem_id` registrations made by keyed 332 calls.
    pub fn mmapper_ipc(&self) -> &cellgov_mem::lanes::LaneMap<u64, u32> {
        &self.state.mmapper_ipc
    }
}

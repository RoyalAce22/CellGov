//! Windows let callers map and release writable parts of a reserved region.
//!
//! Releasing the last window restores the reserved region's contribution to
//! the region map and content hash.

use super::{GuestMemory, MemError, PageHashes, Region, RegionAccess, RESET_PAGE_SIZE};

impl GuestMemory {
    /// Give the bytes `[base, base + size)` a zero-filled `ReadWrite`
    /// region of their own, labelled `label`.
    ///
    /// The call splits the reserved region around the window. Both reserved
    /// pieces retain the region's metadata. The window retains its caching attribute.
    ///
    /// # Errors
    ///
    /// - [`MemError::Unmapped`] when no single region holds the range.
    /// - [`MemError::OverlappingRegions`] when the region that holds it
    ///   is `ReadWrite`.
    pub fn map_window(
        &mut self,
        base: u64,
        size: usize,
        label: &'static str,
    ) -> Result<(), MemError> {
        let idx = self
            .containing_region_index(base, size as u64)
            .ok_or_else(|| MemError::Unmapped(self.fault_context(base)))?;
        let host = &self.regions[idx];
        if host.access == RegionAccess::ReadWrite {
            return Err(MemError::OverlappingRegions);
        }
        let (host_base, host_end) = (host.base, host.end());
        let (host_label, page_size, access) = (host.label, host.page_size, host.access);
        let caching_inhibited = host.caching_inhibited;
        let end = base + size as u64;
        let mut pieces = Vec::with_capacity(3);
        if host_base < base {
            pieces.push(Region::with_access(
                host_base,
                (base - host_base) as usize,
                host_label,
                page_size,
                access,
            ));
        }
        let mut window = Region::with_access(base, size, label, page_size, RegionAccess::ReadWrite);
        window.window = Some((host_label, access));
        pieces.push(window);
        if end < host_end {
            pieces.push(Region::with_access(
                end,
                (host_end - end) as usize,
                host_label,
                page_size,
                access,
            ));
        }
        for piece in &mut pieces {
            piece.caching_inhibited = caching_inhibited;
        }
        self.replace_regions(idx..idx + 1, pieces);
        Ok(())
    }

    /// Return the window at `base` to the reserved region it came from.
    ///
    /// The returned range is zero-filled and gets its original region metadata.
    /// It merges with adjacent reserved pieces of its original region.
    ///
    /// # Errors
    ///
    /// [`MemError::Unmapped`] when no window starts at `base`.
    pub fn unmap_window(&mut self, base: u64) -> Result<(), MemError> {
        let Some((idx, (label, access))) = self
            .regions
            .iter()
            .enumerate()
            .find_map(|(i, r)| r.window.filter(|_| r.base == base).map(|host| (i, host)))
        else {
            return Err(MemError::Unmapped(self.fault_context(base)));
        };
        let window = &self.regions[idx];
        let (window_base, window_end, page_size) = (window.base, window.end(), window.page_size);
        let caching_inhibited = window.caching_inhibited;
        // Raw SPU windows sit side by side, so a neighbour can be another
        // window: only a non-window piece of the same reserved region joins.
        let joins = |other: &Region| {
            other.window.is_none()
                && other.label == label
                && other.access == access
                && other.page_size == page_size
        };
        let first = idx
            .checked_sub(1)
            .filter(|&i| self.regions[i].end() == window_base && joins(&self.regions[i]))
            .unwrap_or(idx);
        let last = Some(idx + 1)
            .filter(|&i| {
                i < self.regions.len()
                    && self.regions[i].base == window_end
                    && joins(&self.regions[i])
            })
            .unwrap_or(idx);
        let joined_base = self.regions[first].base;
        let joined_end = self.regions[last].end();
        let mut joined = Region::with_access(
            joined_base,
            (joined_end - joined_base) as usize,
            label,
            page_size,
            access,
        );
        joined.caching_inhibited = caching_inhibited;
        self.replace_regions(first..last + 1, vec![joined]);
        Ok(())
    }

    /// Replace the regions in `range` with `pieces`, which cover the same
    /// addresses, and their page hashes with fresh ones. The bytes of the
    /// pieces have known values, so the call ends each mark there.
    fn replace_regions(&mut self, range: std::ops::Range<usize>, pieces: Vec<Region>) {
        for piece in &pieces {
            self.end_unsourced(piece.base, piece.size());
        }
        let hashes: Vec<PageHashes> = pieces
            .iter()
            .map(|r| PageHashes::new(r.backing.len().div_ceil(RESET_PAGE_SIZE)))
            .collect();
        self.page_hashes.get_mut().splice(range.clone(), hashes);
        self.regions.splice(range, pieces);
        self.cached_hash.set(None);
    }
}

#[cfg(test)]
#[path = "tests/guest_window_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/caching_attribute_tests.rs"]
mod caching_attribute_tests;

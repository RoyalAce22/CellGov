//! Region installation and validation.
//!
//! To install several regions as one unit, check each range with
//! [`GuestMemory::check_install_region`] before the first install.
//! Pass the already checked ranges as `pending` to detect overlap
//! within the group.

use super::{GuestMemory, MemError, PageHashes, PageSize, Region, RegionAccess, RESET_PAGE_SIZE};

impl GuestMemory {
    /// Insert a fresh zero-filled ReadWrite region.
    ///
    /// # Errors
    ///
    /// - [`MemError::OverlappingRegions`] when the new range overlaps a
    ///   region or an unmodelled span.
    /// - [`MemError::RegionOverflow`] when the new range runs past the end
    ///   of the address space.
    pub fn install_region(
        &mut self,
        base: u64,
        size: usize,
        label: &'static str,
        page_size: PageSize,
    ) -> Result<(), MemError> {
        self.install_region_with_access(base, size, label, page_size, RegionAccess::ReadWrite)
    }

    /// Insert a fresh zero-filled region with access mode `access`.
    ///
    /// # Errors
    ///
    /// As [`Self::install_region`].
    pub fn install_region_with_access(
        &mut self,
        base: u64,
        size: usize,
        label: &'static str,
        page_size: PageSize,
        access: RegionAccess,
    ) -> Result<(), MemError> {
        self.insert_fresh(Region::with_access(base, size, label, page_size, access))
    }

    /// Insert a fresh zero-filled ReadWrite region that is
    /// caching-inhibited storage.
    ///
    /// # Errors
    ///
    /// As [`Self::install_region`].
    pub fn install_caching_inhibited_region(
        &mut self,
        base: u64,
        size: usize,
        label: &'static str,
        page_size: PageSize,
    ) -> Result<(), MemError> {
        self.install_caching_inhibited_region_with_access(
            base,
            size,
            label,
            page_size,
            RegionAccess::ReadWrite,
        )
    }

    /// Insert a fresh zero-filled region with access mode `access` that
    /// is caching-inhibited storage.
    ///
    /// # Errors
    ///
    /// As [`Self::install_region`].
    pub fn install_caching_inhibited_region_with_access(
        &mut self,
        base: u64,
        size: usize,
        label: &'static str,
        page_size: PageSize,
        access: RegionAccess,
    ) -> Result<(), MemError> {
        self.insert_fresh(
            Region::with_access(base, size, label, page_size, access).with_caching_inhibited(),
        )
    }

    /// Insert a fresh zero-filled ReadWrite region
    /// [in pieces](Region::in_pieces) that is caching-inhibited storage.
    ///
    /// # Errors
    ///
    /// As [`Self::install_region`].
    pub fn install_caching_inhibited_region_in_pieces(
        &mut self,
        base: u64,
        size: usize,
        label: &'static str,
        page_size: PageSize,
    ) -> Result<(), MemError> {
        self.insert_fresh(Region::in_pieces(base, size, label, page_size).with_caching_inhibited())
    }

    /// Insert the fresh `region` at its base.
    fn insert_fresh(&mut self, region: Region) -> Result<(), MemError> {
        let (base, size) = (region.base, region.backing.len());
        let insertion = self.install_slot(base, size, &[])?;
        self.regions.insert(insertion, region);
        self.page_hashes
            .get_mut()
            .insert(insertion, PageHashes::new(size.div_ceil(RESET_PAGE_SIZE)));
        self.cached_hash.set(None);
        Ok(())
    }

    /// Check that [`Self::install_region`] accepts `[base, base + size)`
    /// after the installs of the `pending` ranges, and change nothing.
    ///
    /// Each `pending` entry is a `(base, size)` pair that this check
    /// accepted before, with the entries before it as its own `pending`.
    ///
    /// # Errors
    ///
    /// The error that [`Self::install_region`] returns for the range, with
    /// each `pending` range counted as a region.
    pub fn check_install_region(
        &self,
        base: u64,
        size: usize,
        pending: &[(u64, usize)],
    ) -> Result<(), MemError> {
        self.install_slot(base, size, pending).map(|_| ())
    }

    /// The index in `regions` where an install of `[base, base + size)`
    /// goes, or the reason the install refuses the range.
    fn install_slot(
        &self,
        base: u64,
        size: usize,
        pending: &[(u64, usize)],
    ) -> Result<usize, MemError> {
        let new_end = u128::from(base) + size as u128;
        if new_end > u128::from(u64::MAX) {
            return Err(MemError::RegionOverflow {
                base,
                size: size as u64,
            });
        }
        // The regions do not overlap and are in base order. So the region
        // before the slot and the region after it are the only regions
        // that can refuse the range.
        let insertion = self.regions.partition_point(|r| r.base() <= base);
        let neighbours = insertion
            .checked_sub(1)
            .into_iter()
            .chain(Some(insertion))
            .filter_map(|i| self.regions.get(i))
            .map(|r| (r.base(), u128::from(r.base()) + u128::from(r.size())));
        let pending = pending.iter().map(|&(other_base, other_size)| {
            (other_base, u128::from(other_base) + other_size as u128)
        });
        let blocked = neighbours
            .chain(pending)
            .any(|(other_base, other_end)| refuses(other_base, other_end, base, new_end));
        if blocked {
            return Err(MemError::OverlappingRegions);
        }
        let spanned = self
            .unmodelled_spans
            .iter()
            .any(|&(lo, hi)| u128::from(lo) < new_end && base < hi);
        if spanned {
            return Err(MemError::OverlappingRegions);
        }
        Ok(insertion)
    }
}

/// Checks whether an installed or pending region refuses the new range.
///
/// - If the region starts at or below `base`, it refuses the install when
///   `other_end` exceeds `base`. This includes a zero-size install at the
///   start of a nonempty region.
/// - If the region starts above `base`, it refuses the install when
///   `new_end` exceeds `other_base`.
fn refuses(other_base: u64, other_end: u128, base: u64, new_end: u128) -> bool {
    if other_base <= base {
        other_end > u128::from(base)
    } else {
        new_end > u128::from(other_base)
    }
}

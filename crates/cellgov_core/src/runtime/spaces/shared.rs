//! Process-shared mappings: registration, keyed attach and promotion, the segment copy, and alias ranges.

use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, PageSize};
use cellgov_trace::HostWriter;

use crate::runtime::state::Runtime;

use super::table::{AddressSpaceId, SharedMapping, SpaceError};

impl Runtime {
    /// Register a process-shared segment under `key` with one
    /// `(space, base)` view per participating space, installing a
    /// zero-filled region in each. Views stay coherent from here on:
    /// commits landing in one view replicate to the others.
    ///
    /// # Errors
    /// - [`SpaceError::KeyExists`] on a duplicate key.
    /// - [`SpaceError::UnknownSpace`] when a view names a missing space.
    /// - [`SpaceError::ViewInstall`] when `install_region` refuses a view.
    ///   The check of each view comes before any install, so a refusal
    ///   installs no view and registers no mapping. Each earlier view of
    ///   this call in the same space counts as a region.
    pub fn register_shared_mapping(
        &mut self,
        key: u64,
        size: u64,
        views: &[(AddressSpaceId, u64)],
    ) -> Result<(), SpaceError> {
        if self.spaces.shared.contains_key(key) {
            return Err(SpaceError::KeyExists(key));
        }
        for &(space, _) in views {
            if space != AddressSpaceId::BOOT && !self.spaces.extra.contains_key(&space) {
                return Err(SpaceError::UnknownSpace(space.raw()));
            }
        }
        // Every view is checked before any is installed, so a refusal
        // leaves no orphaned region to shift `committed_memory_hash`.
        // The earlier views of the same space count as installed.
        for (idx, &(space, base)) in views.iter().enumerate() {
            let mem = match space {
                AddressSpaceId::BOOT => &self.memory,
                s => self.spaces.extra.get(&s).expect("presence checked above"),
            };
            let pending: Vec<(u64, usize)> = views[..idx]
                .iter()
                .filter(|&&(other_space, _)| other_space == space)
                .map(|&(_, other_base)| (other_base, size as usize))
                .collect();
            mem.check_install_region(base, size as usize, &pending)
                .map_err(SpaceError::ViewInstall)?;
        }
        for &(space, base) in views {
            let mem = match space {
                AddressSpaceId::BOOT => &mut self.memory,
                s => self
                    .spaces
                    .extra
                    .get_mut(&s)
                    .expect("presence checked above"),
            };
            mem.install_region(base, size as usize, "shared", PageSize::Page64K)
                .map_err(SpaceError::ViewInstall)?;
        }
        self.spaces.shared.insert(
            key,
            SharedMapping {
                size,
                views: views.to_vec(),
            },
        );
        Ok(())
    }

    /// Record a keyed-shm window install (the 334 / 337 drain) and keep
    /// the views of one segment coherent across address spaces.
    ///
    /// A mapping registers in [`SpaceTable::shared`](super::table::SpaceTable::shared) when a second
    /// space attaches. Promotion adopts every recorded view and seeds
    /// each from the first, because an attach observes the content
    /// written before it and a repeat map inside the first space holds
    /// its own zero-filled region. A later attach appends to the live
    /// mapping the same way.
    pub(in crate::runtime) fn attach_keyed_shm_view(
        &mut self,
        key: u64,
        size: u64,
        space: AddressSpaceId,
        base: u64,
    ) {
        // A view of another length is not a view of this segment;
        // appending it would break every later containment test.
        if let Some(mapping) = self.spaces.shared.get(key) {
            if mapping.size != size {
                self.lv2_host.log_invariant_break(
                    "spaces.keyed_shm_size_drift",
                    format_args!(
                        "keyed shm 0x{key:016x} mapped with size 0x{size:x} against a live \
                         mapping of size 0x{0:x}; view at 0x{base:x} left unreplicated",
                        mapping.size,
                    ),
                );
                return;
            }
        }
        let entry = self
            .spaces
            .keyed_installs
            .entry(key)
            .or_insert((size, Vec::new()));
        if entry.0 != size {
            self.lv2_host.log_invariant_break(
                "spaces.keyed_shm_size_drift",
                format_args!(
                    "keyed shm 0x{key:016x} mapped with size 0x{size:x} after size \
                     0x{0:x}; view at 0x{base:x} left unreplicated",
                    entry.0,
                ),
            );
            return;
        }
        entry.1.push((space, base));
        if self.spaces.shared.contains_key(key) {
            self.adopt_shared_view(key, size, space, base);
            return;
        }
        let distinct_spaces: std::collections::BTreeSet<AddressSpaceId> =
            entry.1.iter().map(|&(s, _)| s).collect();
        if distinct_spaces.len() < 2 {
            return;
        }
        let views = self
            .spaces
            .keyed_installs
            .get(&key)
            .expect("entry inserted above")
            .1
            .clone();
        // Validate every view before mutating anything: each region
        // was installed by its own drain, so a miss here means the
        // install stream and this bookkeeping diverged.
        for &(view_space, view_base) in &views {
            if !self.shared_view_backed(view_space, view_base, size) {
                self.lv2_host.log_invariant_break(
                    "spaces.keyed_shm_view_unbacked",
                    format_args!(
                        "keyed shm 0x{key:016x}: view at 0x{view_base:x}+0x{size:x} in \
                         space {} has no backing region; replication not registered",
                        view_space.raw(),
                    ),
                );
                return;
            }
        }
        // Every view, the earlier ones included, seeds from the first;
        // see the doc on `attach_keyed_shm_view`.
        let (first, rest) = views.split_first().expect("promotion needs two views");
        for &view in rest {
            self.copy_shared_segment(*first, view, size);
        }
        self.spaces
            .shared
            .insert(key, SharedMapping { size, views });
    }

    /// Drop the view at `(space, base)` of the keyed segment `key`, once
    /// the 335 drain removed its window: commits stop replicating to it
    /// and from it. The detach of the last view drops the mapping.
    pub(in crate::runtime) fn detach_keyed_shm_view(
        &mut self,
        key: u64,
        space: AddressSpaceId,
        base: u64,
    ) {
        if let Some(entry) = self.spaces.keyed_installs.get_mut(&key) {
            entry.1.retain(|&view| view != (space, base));
            if entry.1.is_empty() {
                self.spaces.keyed_installs.remove(&key);
            }
        }
        let emptied = match self.spaces.shared.get_mut(key) {
            Some(mut mapping) => {
                mapping.views.retain(|&view| view != (space, base));
                mapping.views.is_empty()
            }
            None => false,
        };
        if emptied {
            self.spaces.shared.remove(key);
        }
    }

    /// Append one view to a live keyed mapping, seeding it from the
    /// mapping's first view.
    fn adopt_shared_view(&mut self, key: u64, size: u64, space: AddressSpaceId, base: u64) {
        if !self.shared_view_backed(space, base, size) {
            self.lv2_host.log_invariant_break(
                "spaces.keyed_shm_view_unbacked",
                format_args!(
                    "keyed shm 0x{key:016x}: attaching view at 0x{base:x}+0x{size:x} in \
                     space {} has no backing region; view not added",
                    space.raw(),
                ),
            );
            return;
        }
        // A mapping registered with no views has nothing to seed from.
        let Some(first) = self
            .spaces
            .shared
            .get(key)
            .and_then(|mapping| mapping.views.first().copied())
        else {
            self.lv2_host.log_invariant_break(
                "spaces.keyed_shm_mapping_viewless",
                format_args!(
                    "keyed shm 0x{key:016x}: live mapping has no view to seed from; view at \
                     0x{base:x} in space {} not added",
                    space.raw(),
                ),
            );
            return;
        };
        self.copy_shared_segment(first, (space, base), size);
        if let Some(mut mapping) = self.spaces.shared.get_mut(key) {
            mapping.views.push((space, base));
        }
    }

    /// Whether `space` has one `ReadWrite` region wholly containing
    /// `[base, base+size)`. Read-only or reserved backing does not
    /// count: [`Runtime::copy_shared_segment`] reads and writes the
    /// whole window, and a non-`ReadWrite` region would fail both.
    fn shared_view_backed(&self, space: AddressSpaceId, base: u64, size: u64) -> bool {
        let mem = match space {
            AddressSpaceId::BOOT => &self.memory,
            s => match self.spaces.extra.get(&s) {
                Some(m) => m,
                None => return false,
            },
        };
        mem.containing_region(base, size)
            .is_some_and(|r| r.access() == cellgov_mem::RegionAccess::ReadWrite)
    }

    /// Copy the segment bytes visible through `src` into `dst`, and
    /// drop the reservations `dst`'s space holds over the rewritten
    /// bytes. No-op for the trivial self-copy.
    fn copy_shared_segment(
        &mut self,
        src: (AddressSpaceId, u64),
        dst: (AddressSpaceId, u64),
        size: u64,
    ) {
        if src == dst {
            return;
        }
        let src_range = ByteRange::new(GuestAddr::new(src.1), size).expect("validated view range");
        let bytes: Vec<u8> = {
            let mem = match src.0 {
                AddressSpaceId::BOOT => &self.memory,
                s => self.spaces.extra.get(&s).expect("validated view space"),
            };
            mem.read(src_range)
                .expect("validated backing region is readable")
                .to_vec()
        };
        let dst_range = ByteRange::new(GuestAddr::new(dst.1), size).expect("validated view range");
        // A seed is the host's copy, not a unit's store, so it exempts
        // nobody; see the doc on `Runtime::host_write`.
        // [PPC-Book2 p:10 s:1.7.3.1] a modification by some other
        // mechanism loses the reservation.
        let written = self.host_write(HostWriter::SharedViewSeed, dst.0, dst_range, &bytes, None);
        let why = "validated backing region accepts the segment write";
        // A seed that no register file settles stops the run; the seed
        // lands nothing.
        let site = "runtime.shared_seed_write_refused";
        self.landed_or_stopped(written, site, why);
    }
}

impl Runtime {
    /// Sibling-view aliases of `range` as seen from `unit`'s space;
    /// [`Runtime::shared_alias_ranges_in`] with the unit's space.
    pub fn shared_alias_ranges(&self, unit: UnitId, range: ByteRange) -> Vec<ByteRange> {
        self.shared_alias_ranges_in(self.spaces.space_of(unit), range)
    }

    /// Sibling-view aliases of `range` as seen from `space`.
    ///
    /// For each shared view in `space` that `range` reaches, the result
    /// holds the part of `range` inside that view, through each other view
    /// of its segment. The commit pipeline's fanout replicates the same
    /// parts, so the aliases are the bytes a commit would reach.
    ///
    /// Dependency analysis reads these so two cross-space writes to the
    /// same shared bytes never prove independent. A host write names
    /// its own space, which [`crate::StepObservations::host_writes`]
    /// carries beside each range.
    pub fn shared_alias_ranges_in(
        &self,
        space: AddressSpaceId,
        range: ByteRange,
    ) -> Vec<ByteRange> {
        super::fanout::fanout_targets(&self.spaces, space, range)
            .into_iter()
            .map(|(_, alias)| alias)
            .collect()
    }
}

/// Each part of `range` inside a view in `space`, with that view's base.
///
/// The views belong to one shared segment of `size` bytes. A range can run
/// out of a view into the region beside it, so a part can be shorter than
/// `range`.
pub(super) fn pieces_in_views(
    range: ByteRange,
    space: AddressSpaceId,
    views: &[(AddressSpaceId, u64)],
    size: u64,
) -> impl Iterator<Item = (u64, ByteRange)> + '_ {
    let (start, end) = (range.start().raw(), range.end().raw());
    views.iter().filter_map(move |&(view_space, base)| {
        let (lo, hi) = (start.max(base), end.min(base.saturating_add(size)));
        (view_space == space && lo < hi)
            .then(|| ByteRange::new(GuestAddr::new(lo), hi - lo))
            .flatten()
            .map(|piece| (base, piece))
    })
}

/// Every view of one shared segment except the view at `base` in `space`.
///
/// The views come in registration order. A second view in the same space
/// aliases the same bytes, so the filter skips the one view at `base` alone.
pub(super) fn sibling_views(
    views: &[(AddressSpaceId, u64)],
    space: AddressSpaceId,
    base: u64,
) -> impl Iterator<Item = (AddressSpaceId, u64)> + '_ {
    views
        .iter()
        .copied()
        .filter(move |&(view_space, view_base)| !(view_space == space && view_base == base))
}

impl Runtime {
    /// Guard a direct write that skips the commit pipeline's shared-view
    /// fanout.
    ///
    /// A write into a shared view of `space` would leave the sibling
    /// views incoherent. The guard logs `site` as an invariant break, so
    /// the witness stays loud in a release build, then fails a debug
    /// assertion. `what` names the write and `replication` names the
    /// replication that is not modeled.
    #[inline]
    pub(in crate::runtime) fn guard_unreplicated_write(
        &mut self,
        site: &'static str,
        what: &str,
        replication: &str,
        space: AddressSpaceId,
        range: ByteRange,
    ) {
        if !self.range_intersects_shared_view(space, range) {
            return;
        }
        self.lv2_host.log_invariant_break(
            site,
            format_args!(
                "{what} at 0x{:x}+0x{:x} targets a shared view in space {}; \
                 cross-space replication of {replication} is not modeled, sibling \
                 views are now incoherent",
                range.start().raw(),
                range.length(),
                space.raw(),
            ),
        );
        debug_assert!(
            false,
            "{what} at {:#x}+{:#x} targets a shared view in space {}; \
             cross-space replication of {replication} is not modeled",
            range.start().raw(),
            range.length(),
            space.raw(),
        );
    }
}

#[cfg(test)]
#[path = "tests/shared_view_store_tests.rs"]
mod shared_view_store_tests;

#[cfg(test)]
#[path = "tests/shared_view_span_tests.rs"]
mod shared_view_span_tests;

#[cfg(test)]
#[path = "tests/shared_view_install_check_tests.rs"]
mod shared_view_install_check_tests;

#[cfg(test)]
#[path = "tests/unreplicated_write_guard_tests.rs"]
mod unreplicated_write_guard_tests;

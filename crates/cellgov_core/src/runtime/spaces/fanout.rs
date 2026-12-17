//! Replicating committed writes across the views of a shared segment.

use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_trace::HostWriter;

use crate::commit::StagedBatch;
use crate::runtime::host_write::HostWriteTarget;
use crate::runtime::state::Runtime;

use super::table::{AddressSpaceId, SpaceTable};

impl Runtime {
    /// Replicate the committed writes that landed in a shared view into
    /// every sibling view, and return the reservations that cleared.
    ///
    /// Runs after a successful commit, inside the same batch boundary;
    /// mappings in key order, views in registration order. Each write
    /// spares its emitter's reservation; see
    /// [`Runtime::fanout_committed_range`].
    pub(in crate::runtime) fn fanout_shared_writes(
        &mut self,
        source_space: AddressSpaceId,
        effects: &[cellgov_effects::Effect],
    ) -> usize {
        if self.spaces.shared.is_empty() {
            return 0;
        }
        let mut cleared = 0usize;
        for effect in effects {
            let (range, source) = match effect {
                cellgov_effects::Effect::SharedWriteIntent { range, source, .. } => {
                    (*range, *source)
                }
                // A conditional store commits to the source space only,
                // so one through a shared view leaves the siblings
                // incoherent. No producer does that yet; the assertion
                // names the first.
                cellgov_effects::Effect::ConditionalStore { range, .. } => {
                    debug_assert!(
                        !self.range_intersects_shared_view(source_space, *range),
                        "ConditionalStore at {:#x}+{:#x} targets a shared view; \
                         cross-space atomic replication is not modeled",
                        range.start().raw(),
                        range.length(),
                    );
                    // The assertion compiles out under `--release`; the
                    // invariant break covers that profile.
                    if self.range_intersects_shared_view(source_space, *range) {
                        self.lv2_host.log_invariant_break(
                            "spaces.conditional_store_targets_shared_view",
                            format_args!(
                                "ConditionalStore at 0x{:x}+0x{:x} targets a shared view \
                                 in space {}; cross-space atomic replication is not \
                                 modeled, sibling views are now incoherent",
                                range.start().raw(),
                                range.length(),
                                source_space.raw(),
                            ),
                        );
                    }
                    continue;
                }
                _ => continue,
            };
            // The storing unit keeps its reservation over every alias;
            // see the doc on `Runtime::fanout_committed_range`.
            // [PPC-Book2 p:10 s:1.7.3.1] the granule holds the real
            // address an effective address maps to, and only another
            // processor's store clears it.
            cleared += self.fanout_committed_range(source_space, range, Some(source));
        }
        cleared
    }

    /// Checks the sibling writes of the validated batch `effects` before
    /// any of the batch lands. Returns whether a register file cannot
    /// settle them, in which case the caller lands none of the batch.
    ///
    /// `batch` is what the commit pipeline staged from `effects`. The
    /// check judges:
    ///
    /// - the siblings of every `SharedWriteIntent` together;
    /// - a sibling in `source_space` together with every staged write.
    ///
    /// A refusal latches the stop
    /// ([`crate::runtime::UnsettledHostWrite`]), which names a sibling
    /// write.
    ///
    /// A batch that the drain refuses passes this check. The commit
    /// pipeline then refuses the batch with its own memory error.
    pub(in crate::runtime) fn latch_unsettled_batch_fanout(
        &mut self,
        source_space: AddressSpaceId,
        effects: &[cellgov_effects::Effect],
        batch: &StagedBatch,
    ) -> bool {
        if self.spaces.shared.is_empty() {
            return false;
        }
        let Some(staged) = batch.ranges() else {
            return false;
        };
        let own = super::resolve_space_memory(&self.memory, &self.spaces, source_space);
        if batch.check_drain(own).is_err() {
            return false;
        }
        let sources: Vec<ByteRange> = effects
            .iter()
            .filter_map(|effect| match effect {
                cellgov_effects::Effect::SharedWriteIntent { range, .. } => Some(*range),
                _ => None,
            })
            .collect();
        let targets: Vec<HostWriteTarget> = sources
            .iter()
            .flat_map(|&range| fanout_targets(&self.spaces, source_space, range))
            .map(|(space, range)| HostWriteTarget {
                writer: HostWriter::SharedViewFanout,
                space,
                range,
            })
            .collect();
        if self.latch_unsettled(&targets).is_some() {
            return true;
        }
        let Some(named) = targets.iter().find(|t| t.space == source_space) else {
            return false;
        };
        let mem = super::resolve_space_memory(&self.memory, &self.spaces, source_space);
        let joint: Vec<ByteRange> = targets
            .iter()
            .filter(|t| t.space == source_space)
            .map(|t| t.range)
            .chain(staged.iter().copied())
            .collect();
        let Some(register_file) = mem.unsettled_by(&joint, &[]) else {
            return false;
        };
        let stop = crate::runtime::UnsettledHostWrite {
            writer: named.writer,
            space: named.space,
            addr: named.range.start().raw(),
            register_file,
            owners: crate::runtime::host_write::refusing_files(mem, &joint, register_file),
        };
        self.unsettled_host_write.get_or_insert(stop);
        true
    }

    /// Replicate one committed range from `source_space` into every
    /// sibling view of the shared segment it lands in, and return the
    /// reservations that cleared.
    ///
    /// `exempt` is the one unit whose reservation survives the
    /// replicated write: [`Runtime::fanout_shared_writes`] passes the
    /// store's emitter, a DMA landing its issuer. A unit belongs to one
    /// space, so the id matches a holder in one table and nothing in
    /// every other.
    /// [PPC-Book2 p:10 s:1.7.3.1] a reservation granule holds the real
    /// address an effective address maps to, so every view of one
    /// segment names one granule, and only another processor's store
    /// clears it.
    ///
    /// The bytes are read back out of committed memory, so a
    /// partial-overlap write replicates what the pipeline applied.
    ///
    /// The siblings land all-or-none. When a register file cannot settle
    /// one of them, no sibling lands, the run stops
    /// ([`crate::runtime::UnsettledHostWrite`]), and the count is zero.
    /// The caller settled the source write before it landed.
    pub(in crate::runtime) fn fanout_committed_range(
        &mut self,
        source_space: AddressSpaceId,
        range: ByteRange,
        exempt: Option<UnitId>,
    ) -> usize {
        if self.spaces.shared.is_empty() {
            return 0;
        }
        let mut cleared = 0usize;
        let mut replications: Vec<(Vec<u8>, AddressSpaceId, u64)> = Vec::new();
        let source_mem = match source_space {
            AddressSpaceId::BOOT => Some(&self.memory),
            s => self.spaces.extra.get(&s),
        };
        for mapping in self.spaces.shared.values() {
            // A write can run out of a view into the region beside it;
            // only the part inside the view has siblings.
            for (source_base, piece) in
                super::shared::pieces_in_views(range, source_space, &mapping.views, mapping.size)
            {
                // A space with no memory committed nothing, so there is
                // nothing to replicate.
                let Some(mem) = source_mem else {
                    self.lv2_host.log_invariant_break(
                        "runtime.fanout_source_space_missing",
                        format_args!(
                            "a shared view in space {} has no memory; \
                             the write at 0x{:x} is not replicated",
                            source_space.raw(),
                            piece.start().raw()
                        ),
                    );
                    continue;
                };
                // An unreadable piece committed nothing, so there is
                // nothing to replicate; only an effect that never landed
                // reaches here.
                let Some(committed) = mem.read(piece) else {
                    continue;
                };
                let offset = piece.start().raw() - source_base;
                replications.extend(
                    super::shared::sibling_views(&mapping.views, source_space, source_base).map(
                        |(dst_space, dst_base)| (committed.to_vec(), dst_space, dst_base + offset),
                    ),
                );
            }
        }
        let targets: Vec<HostWriteTarget> = replications
            .iter()
            .map(|(bytes, dst_space, dst_addr)| HostWriteTarget {
                writer: HostWriter::SharedViewFanout,
                space: *dst_space,
                range: ByteRange::new(GuestAddr::new(*dst_addr), bytes.len() as u64)
                    .expect("replication range mirrors a validated committed range"),
            })
            .collect();
        // The views stay coherent at a stop only when no sibling lands, so
        // every sibling is checked before the first one lands.
        if self.latch_unsettled(&targets).is_some() {
            return 0;
        }
        for ((bytes, _, _), target) in replications.iter().zip(targets) {
            let written = self.host_write(
                HostWriter::SharedViewFanout,
                target.space,
                target.range,
                bytes,
                exempt,
            );
            let why = "sibling view region installed at registration, and its register files \
                       settled every sibling";
            let site = "runtime.fanout_write_refused";
            cleared += self.landed_or_stopped(written, site, why).unwrap_or(0);
        }
        cleared
    }
}

/// Each sibling-view range, with its space, that the fanout of a write
/// over `range` in `source_space` lands in, in the order the fanout
/// lands them.
pub(in crate::runtime) fn fanout_targets(
    spaces: &SpaceTable,
    source_space: AddressSpaceId,
    range: ByteRange,
) -> Vec<(AddressSpaceId, ByteRange)> {
    let mut out = Vec::new();
    for mapping in spaces.shared.values() {
        for (source_base, piece) in
            super::shared::pieces_in_views(range, source_space, &mapping.views, mapping.size)
        {
            let offset = piece.start().raw() - source_base;
            out.extend(
                super::shared::sibling_views(&mapping.views, source_space, source_base).filter_map(
                    |(dst_space, dst_base)| {
                        ByteRange::new(GuestAddr::new(dst_base + offset), piece.length())
                            .map(|dst| (dst_space, dst))
                    },
                ),
            );
        }
    }
    out
}

#[cfg(test)]
#[path = "tests/batch_fanout_settle_tests.rs"]
mod batch_settle_tests;

#[cfg(test)]
#[path = "tests/batch_fanout_drain_tests.rs"]
mod batch_drain_tests;

#[cfg(test)]
#[path = "tests/batch_fanout_order_tests.rs"]
mod batch_order_tests;

impl Runtime {
    /// Whether `range` lies inside any shared view of `space`.
    pub(in crate::runtime) fn range_intersects_shared_view(
        &self,
        space: AddressSpaceId,
        range: cellgov_mem::ByteRange,
    ) -> bool {
        let (start, len) = (range.start().raw(), range.length());
        self.spaces.shared.values().any(|mapping| {
            mapping.views.iter().any(|&(view_space, base)| {
                view_space == space
                    && start < base + mapping.size
                    && start.saturating_add(len) > base
            })
        })
    }
}

//! Replicating committed writes across the views of a shared segment.

use cellgov_event::UnitId;
use cellgov_mem::{BatchDryRun, ByteRange, GuestAddr, GuestMemory, MemError, StagedWrite};
use cellgov_trace::HostWriter;

use crate::commit::{fanout_source, FanoutSource, StagedBatch};
use crate::runtime::host_write::{first_refused, HostWriteTarget};
use crate::runtime::state::Runtime;
use crate::runtime::UnsettledHostWrite;

use super::table::{AddressSpaceId, SpaceTable};

impl Runtime {
    /// Replicate the committed writes that landed in a shared view into
    /// every sibling view, and return the reservations that cleared.
    ///
    /// Runs after a successful commit, inside the same batch boundary. It
    /// visits mappings in key order and views in registration order. The
    /// writes are those that [`crate::commit::fanout_source`] names under
    /// `label_base`, and each spares the unit that it names; see
    /// [`Runtime::fanout_committed_range`].
    ///
    /// The drain landed each sibling in `source_space` with its source
    /// write ([`Runtime::latch_unsettled_batch_fanout`]), and the tap got
    /// it there. For those siblings, the fanout runs only the other steps
    /// of a host write after its bytes land ([`Runtime::record_host_write`]).
    pub(in crate::runtime) fn fanout_shared_writes(
        &mut self,
        source_space: AddressSpaceId,
        effects: &[cellgov_effects::Effect],
        label_base: u32,
    ) -> usize {
        if self.spaces.shared.is_empty() {
            return 0;
        }
        let mut cleared = 0usize;
        for effect in effects {
            let (range, exempt) = match effect {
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
                _ => match fanout_source(effect, label_base) {
                    FanoutSource::Range(range, exempt) => (range, exempt),
                    FanoutSource::NotReplicated => continue,
                    // Validation refuses a label write with no range, so
                    // only a broken commit invariant reaches here.
                    FanoutSource::UnresolvedLabel { offset } => {
                        self.lv2_host.log_invariant_break(
                            "spaces.fanout_label_write_unresolved",
                            format_args!(
                                "a committed label write at offset 0x{offset:x} resolves \
                                 to no range under label base 0x{label_base:x}; \
                                 the sibling views of space {} are not written",
                                source_space.raw(),
                            ),
                        );
                        continue;
                    }
                },
            };
            // The storing unit keeps its reservation over every alias,
            // and a label write spares no unit; see the doc on
            // `Runtime::fanout_committed_range`.
            // [PPC-Book2 p:10 s:1.7.3.1] the granule holds the real
            // address an effective address maps to, and only another
            // processor's store clears it.
            cleared += self.fanout_range(source_space, range, exempt, true);
        }
        cleared
    }

    /// Checks the sibling writes of the validated `batch` before any of
    /// the batch lands. Returns the writes that the drain lands with each
    /// staged write, or `None` when a register file cannot settle the
    /// siblings. On `None`, the caller lands none of the batch.
    ///
    /// The sources are the writes whose stage `batch` records
    /// ([`StagedBatch::shared_stages`]). A view aliases its sibling, so a
    /// sibling in `source_space` lands with its source write, in stage
    /// order. The returned writes are those siblings
    /// ([`crate::commit::CommitPipeline::land`]). The files judge the
    /// siblings in two steps:
    ///
    /// - first the siblings in `source_space`, in the drain;
    /// - then each sibling in another space, where the fanout lands it
    ///   after the drain ([`Runtime::fanout_shared_writes`]).
    ///
    /// A refusal latches the stop
    /// ([`crate::runtime::UnsettledHostWrite`]), which names a sibling
    /// write.
    ///
    /// When the drain refuses the batch without its siblings, the result
    /// holds no write. The commit pipeline then refuses the batch with its
    /// own memory error.
    pub(in crate::runtime) fn latch_unsettled_batch_fanout(
        &mut self,
        source_space: AddressSpaceId,
        batch: &StagedBatch,
    ) -> Option<Vec<Vec<StagedWrite>>> {
        if self.spaces.shared.is_empty() {
            return Some(Vec::new());
        }
        let Some(shared) = batch.shared_stages() else {
            return Some(Vec::new());
        };
        let own = super::resolve_space_memory(&self.memory, &self.spaces, source_space);
        if batch.check_drain_with_aliases(own, &[]).is_err() {
            return Some(Vec::new());
        }
        let aliases = same_space_aliases(&self.spaces, source_space, batch, shared);
        let stop = match batch.check_drain_with_aliases(own, &aliases) {
            Err(refusal) if file_refusal(refusal).is_some() => {
                same_space_stop(batch, own, source_space, &aliases)
            }
            // The drain lands the siblings, so the commit pipeline refuses
            // the batch with any other refusal.
            Err(_) => None,
            Ok(()) => {
                // In range: `StagedBatch::stage_shared` records the index
                // of its one push just before it pushes, and no write
                // leaves a batch before it lands.
                let sources: Vec<ByteRange> = shared
                    .iter()
                    .map(|&stage| batch.writes()[stage].range)
                    .collect();
                fanout_stop(&self.memory, &self.spaces, source_space, &sources)
            }
        };
        let Some(stop) = stop else {
            return Some(aliases);
        };
        self.unsettled_host_write.get_or_insert(stop);
        None
    }

    /// Replicate one committed range from `source_space` into every
    /// sibling view of the shared segment it lands in, and return the
    /// reservations that cleared.
    ///
    /// `exempt` is the one unit whose reservation survives the
    /// replicated write: [`Runtime::fanout_shared_writes`] passes a shared
    /// write's emitter and `None` for a label write. A unit belongs to one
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
        self.fanout_range(source_space, range, exempt, false)
    }

    /// As [`Runtime::fanout_committed_range`]. With `same_space_landed`
    /// set, the caller landed each sibling in `source_space` already, so
    /// the fanout runs only [`Runtime::record_host_write`] for it.
    fn fanout_range(
        &mut self,
        source_space: AddressSpaceId,
        range: ByteRange,
        exempt: Option<UnitId>,
        same_space_landed: bool,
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
        debug_assert!(
            !same_space_landed
                || names_same_space_siblings(&self.spaces, source_space, range, &targets),
            "the drain and the fanout name different siblings of the write at {:#x}",
            range.start().raw(),
        );
        let landed = |target: &HostWriteTarget| same_space_landed && target.space == source_space;
        let unlanded: Vec<HostWriteTarget> =
            targets.iter().filter(|t| !landed(t)).copied().collect();
        // The views stay coherent at a stop only when no sibling lands, so
        // every sibling is checked before the first one lands.
        if self.latch_unsettled(&unlanded).is_some() {
            return 0;
        }
        for ((bytes, _, _), target) in replications.iter().zip(targets) {
            if landed(&target) {
                cleared += self.record_host_write(
                    HostWriter::SharedViewFanout,
                    target.space,
                    target.range,
                    exempt,
                );
                continue;
            }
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
    fanout_pieces(spaces, source_space, range)
        .into_iter()
        .map(|(space, sibling, _)| (space, sibling))
        .collect()
}

/// Whether the siblings in `source_space` among `targets` are those that
/// [`same_space_aliases`] gives the drain for a write over `range`, which
/// the fanout then takes as landed.
fn names_same_space_siblings(
    spaces: &SpaceTable,
    source_space: AddressSpaceId,
    range: ByteRange,
    targets: &[HostWriteTarget],
) -> bool {
    let named = fanout_targets(spaces, source_space, range)
        .into_iter()
        .filter(|&(space, _)| space == source_space)
        .map(|(_, sibling)| sibling);
    targets
        .iter()
        .filter(|target| target.space == source_space)
        .map(|target| target.range)
        .eq(named)
}

/// As [`fanout_targets`], with the offset in `range` of the bytes that
/// each sibling-view range takes.
fn fanout_pieces(
    spaces: &SpaceTable,
    source_space: AddressSpaceId,
    range: ByteRange,
) -> Vec<(AddressSpaceId, ByteRange, usize)> {
    let mut out = Vec::new();
    for mapping in spaces.shared.values() {
        for (source_base, piece) in
            super::shared::pieces_in_views(range, source_space, &mapping.views, mapping.size)
        {
            let offset = piece.start().raw() - source_base;
            let taken = (piece.start().raw() - range.start().raw()) as usize;
            out.extend(
                super::shared::sibling_views(&mapping.views, source_space, source_base).filter_map(
                    |(dst_space, dst_base)| {
                        ByteRange::new(GuestAddr::new(dst_base + offset), piece.length())
                            .map(|dst| (dst_space, dst, taken))
                    },
                ),
            );
        }
    }
    out
}

/// The sibling writes in `source_space` of each staged write of `batch`,
/// in stage order, for [`crate::commit::StagedBatch::check_drain_with_aliases`].
///
/// `shared` holds the stage index of each write that
/// [`crate::commit::fanout_source`] names, in ascending order. Only those
/// writes have siblings; any other staged write gets none, whatever its
/// range.
fn same_space_aliases(
    spaces: &SpaceTable,
    source_space: AddressSpaceId,
    batch: &StagedBatch,
    shared: &[usize],
) -> Vec<Vec<StagedWrite>> {
    let mut next = shared.iter().peekable();
    batch
        .writes()
        .iter()
        .enumerate()
        .map(|(stage, write)| {
            if next.next_if(|&&source| source == stage).is_none() {
                return Vec::new();
            }
            // The caller's drain dry run accepted `write`, so its bytes span
            // its range; each piece lies inside that range.
            let bytes = write.bytes.as_slice();
            fanout_pieces(spaces, source_space, write.range)
                .into_iter()
                .filter(|&(space, _, _)| space == source_space)
                .map(|(_, sibling, taken)| {
                    let length = sibling.length() as usize;
                    StagedWrite::new(sibling, &bytes[taken..taken + length])
                })
                .collect()
        })
        .collect()
}

/// The register file and the count of refusing files of a refusal that
/// stops the run, or `None` for any other refusal.
///
/// Only a register file stops the run ([`crate::runtime::UnsettledHostWrite`]).
fn file_refusal(refusal: MemError) -> Option<(u64, u32)> {
    match refusal {
        MemError::RegisterChangeUnsettled { real, .. } => Some((real, 1)),
        MemError::OwnedByDevice { real, owners, .. } => Some((real, owners)),
        _ => None,
    }
}

/// The stop that the fanout latches when it lands the siblings of
/// `sources` in other spaces after the drain, or `None` when every such
/// sibling lands.
///
/// The drain lands the siblings in `source_space`, and changes no other
/// space. The dry run takes the sources in order, as
/// [`Runtime::fanout_shared_writes`] lands them:
///
/// - the files of each space judge the source's siblings in that space
///   together, and the stop names a sibling by
///   [`crate::runtime::host_write::first_refused`];
/// - then each sibling lands alone ([`Runtime::host_write`]).
fn fanout_stop(
    memory: &GuestMemory,
    spaces: &SpaceTable,
    source_space: AddressSpaceId,
    sources: &[ByteRange],
) -> Option<UnsettledHostWrite> {
    let mut runs: Vec<(AddressSpaceId, BatchDryRun<'_>)> = Vec::new();
    let stop =
        |space: AddressSpaceId, sibling: ByteRange, (register_file, owners)| UnsettledHostWrite {
            writer: HostWriter::SharedViewFanout,
            space,
            addr: sibling.start().raw(),
            register_file,
            owners,
        };
    for &source in sources {
        let mut targets = fanout_targets(spaces, source_space, source);
        targets.retain(|&(space, _)| space != source_space);
        let refused = first_refused(
            &targets,
            |&t| t,
            |space, siblings| {
                let run = dry_run_of(&mut runs, memory, spaces, space);
                run.judge(siblings).err().and_then(file_refusal)
            },
        );
        if let Some((&(space, named), refusal)) = refused {
            return Some(stop(space, named, refusal));
        }
        for &(space, sibling) in &targets {
            let run = dry_run_of(&mut runs, memory, spaces, space);
            if let Some(refusal) = run.write(sibling).err().and_then(file_refusal) {
                return Some(stop(space, sibling, refusal));
            }
        }
    }
    None
}

/// The dry run of `space` in `runs`. When `runs` holds none, it starts one
/// from the memory of `space` as it is now.
///
/// # Panics
///
/// Panics if `space` does not exist.
fn dry_run_of<'r, 'a>(
    runs: &'r mut Vec<(AddressSpaceId, BatchDryRun<'a>)>,
    memory: &'a GuestMemory,
    spaces: &'a SpaceTable,
    space: AddressSpaceId,
) -> &'r mut BatchDryRun<'a> {
    let at = match runs.iter().position(|&(s, _)| s == space) {
        Some(at) => at,
        None => {
            let mem = super::resolve_space_memory(memory, spaces, space);
            runs.push((space, mem.dry_run()));
            runs.len() - 1
        }
    };
    &mut runs[at].1
}

/// The stop for the same-space siblings `aliases` of `batch` in
/// `source_space`, judged with their source writes in stage order, or
/// `None` when the files settle them.
fn same_space_stop(
    batch: &StagedBatch,
    mem: &GuestMemory,
    source_space: AddressSpaceId,
    aliases: &[Vec<StagedWrite>],
) -> Option<UnsettledHostWrite> {
    let first = aliases.iter().flatten().next()?.range;
    let (refused, register_file, owners) = refused_sibling(batch, mem, aliases)?;
    Some(UnsettledHostWrite {
        writer: HostWriter::SharedViewFanout,
        space: source_space,
        addr: refused.unwrap_or(first).start().raw(),
        register_file,
        owners,
    })
}

/// The file that refuses the same-space siblings `aliases` of `batch`,
/// and the count of refusing files, or `None` when the files settle them.
///
/// Only a register file refuses a sibling. The drain lands the siblings,
/// so the commit pipeline refuses the batch with any other refusal.
fn sibling_refusal(
    batch: &StagedBatch,
    mem: &GuestMemory,
    aliases: &[Vec<StagedWrite>],
) -> Option<(u64, u32)> {
    batch
        .check_drain_with_aliases(mem, aliases)
        .err()
        .and_then(file_refusal)
}

/// The refusal of the same-space siblings `aliases` of `batch`, with the
/// sibling that the stop names, or `None` when the files settle them.
///
/// The stop names a sibling as [`crate::runtime::host_write::unsettled_target`]
/// does, in stage order. It names the first sibling that a file refuses
/// together with its source write and the earlier stages. Else it names
/// the first sibling of the first stage that a file refuses. The file and
/// the count come from that judgement. When no stage alone shows the
/// refusal, the sibling is `None`, and the file and the count are those of
/// the whole batch.
fn refused_sibling(
    batch: &StagedBatch,
    mem: &GuestMemory,
    aliases: &[Vec<StagedWrite>],
) -> Option<(Option<ByteRange>, u64, u32)> {
    let (whole_file, whole_owners) = sibling_refusal(batch, mem, aliases)?;
    let mut judged: Vec<Vec<StagedWrite>> = Vec::with_capacity(aliases.len());
    for siblings in aliases {
        for sibling in siblings {
            judged.push(vec![sibling.clone()]);
            if let Some((file, owners)) = sibling_refusal(batch, mem, &judged) {
                return Some((Some(sibling.range), file, owners));
            }
            judged.pop();
        }
        judged.push(siblings.clone());
        if let (Some((file, owners)), Some(first)) =
            (sibling_refusal(batch, mem, &judged), siblings.first())
        {
            return Some((Some(first.range), file, owners));
        }
    }
    Some((None, whole_file, whole_owners))
}

#[cfg(test)]
#[path = "tests/batch_fanout_settle_tests.rs"]
mod batch_settle_tests;

#[cfg(test)]
#[path = "tests/batch_fanout_drain_tests.rs"]
mod batch_drain_tests;

#[cfg(test)]
#[path = "tests/batch_fanout_joint_tests.rs"]
mod batch_joint_tests;

#[cfg(test)]
#[path = "tests/batch_fanout_order_tests.rs"]
mod batch_order_tests;

#[cfg(test)]
#[path = "tests/shared_view_store_order_console_tests.rs"]
mod shared_view_store_order_console_tests;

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

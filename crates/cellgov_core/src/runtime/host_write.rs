//! Host writes to guest memory outside a unit's commit batch.
//!
//! [`Runtime::host_write`] validates each write, clears reservations,
//! invalidates decoded code, and records the write. A caller that needs
//! atomic acceptance must validate its full set before landing any write.
//! [`Runtime::latch_unsettled`] performs this check for register files.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestMemory, MemError, StagedWrite, StagingMemory};
use cellgov_trace::{HostWriter, TraceRecord};

use super::spaces::{AddressSpaceId, SpaceTable};
use super::types::RuntimeMode;
use super::Runtime;

/// One guest write host-side code landed, as
/// [`crate::StepObservations::host_writes`] publishes it.
///
/// - Only a write that landed has an entry; a refused write has none.
/// - Every [`RuntimeMode`] publishes the entry. The mode gates only the
///   [`TraceRecord::HostWrite`] record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostWrite {
    /// The mechanism that wrote the bytes.
    pub writer: HostWriter,
    /// The space the write landed in.
    ///
    /// This is not always the space of the unit whose step the write
    /// belongs to: a wake continuation lands in the waiter's space, and a
    /// timer expiry's repair write in the expiring waiter's space.
    /// Resolve [`Self::range`] against this space, through
    /// [`Runtime::shared_alias_ranges_in`].
    pub space: AddressSpaceId,
    /// The bytes the write covered, in [`Self::space`].
    pub range: ByteRange,
}

/// A host write that a register file could not settle, which stops the
/// run with [`crate::StepError::HostWriteUnsettled`].
///
/// The file refuses the write in one of these cases:
/// - the write changes a DMA window whose generation the file's record
///   names, and the file's expiry refuses the change;
/// - the file's device owns a byte of the write, or of the main storage
///   that a DMA transfer reads for it ([`cellgov_mem::RegisterOwned`]).
///
/// The writer models hardware or the kernel that finishes an action, so
/// it cannot refuse the guest after the fact. The run stops, and the write
/// lands nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsettledHostWrite {
    /// The mechanism that wrote the bytes.
    pub writer: HostWriter,
    /// The space the write was to land in.
    pub space: AddressSpaceId,
    /// The address of the write's first byte, in [`Self::space`].
    pub addr: u64,
    /// The real address of the first word of the register file. When
    /// several files own the refused byte, this is the lowest of them.
    pub register_file: u64,
    /// The number of register files that refuse the write at one point:
    /// - for a byte that a device owns, the files whose owned ranges hold
    ///   the first owned byte ([`GuestMemory::owner_count`]). A file that
    ///   owns only a later byte of the write is not counted.
    /// - for a window change that a file's expiry refuses, 1. Another file
    ///   whose expiry also refuses the change is not counted.
    pub owners: u32,
}

impl std::fmt::Display for UnsettledHostWrite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "a {:?} host write at 0x{:x} in space {} is one that the register file at \
             real 0x{:016x} cannot settle (refusing files: {})",
            self.writer,
            self.addr,
            self.space.raw(),
            self.register_file,
            self.owners,
        )
    }
}

/// The number of register files that refuse `ranges` when `register_file`
/// is the file that [`GuestMemory::unsettled_by`] names.
///
/// - When a device owns a byte of `ranges`, the number is the count of
///   files that own the first owned byte.
/// - Otherwise the expiry of `register_file` refuses a window change, and
///   the number is 1.
pub(in crate::runtime) fn refusing_files(
    mem: &GuestMemory,
    ranges: &[ByteRange],
    register_file: u64,
) -> u32 {
    ranges
        .iter()
        .find_map(|r| mem.owned_in(r.start().raw(), r.length()))
        .filter(|&(_, owner)| owner == register_file)
        .map_or(1, |(byte, _)| mem.owner_count(byte))
}

/// One host write that a caller is about to land, as a settlement check
/// reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::runtime) struct HostWriteTarget {
    /// The mechanism that writes the bytes.
    pub(in crate::runtime) writer: HostWriter,
    /// The space the write lands in.
    pub(in crate::runtime) space: AddressSpaceId,
    /// The bytes the write covers, in [`Self::space`].
    pub(in crate::runtime) range: ByteRange,
}

/// The stop that the first space a register file cannot settle names, or
/// `None` when the files of every space settle `targets`.
///
/// Each space's register files judge all of that space's targets
/// together. The stop names the first target of that space that a file
/// refuses on its own, because [`UnsettledHostWrite`] names a write that
/// changes a recorded window. When the files refuse only the set, the
/// stop names the first target of that space.
///
/// # Panics
///
/// Panics if a target names a space that does not exist.
pub(in crate::runtime) fn unsettled_target(
    memory: &GuestMemory,
    spaces: &SpaceTable,
    targets: &[HostWriteTarget],
) -> Option<UnsettledHostWrite> {
    let (named, (register_file, owners)) = first_refused(
        targets,
        |t| (t.space, t.range),
        |space, ranges| {
            let mem = super::spaces::resolve_space_memory(memory, spaces, space);
            mem.unsettled_by(ranges, &[])
                .map(|file| (file, refusing_files(mem, ranges, file)))
        },
    )?;
    Some(UnsettledHostWrite {
        writer: named.writer,
        space: named.space,
        addr: named.range.start().raw(),
        register_file,
        owners,
    })
}

/// The target of `targets` that a stop names, with its refusal, or `None`
/// when `judge` refuses no space's targets.
///
/// This is the one rule that names the write of a refused set. `key`
/// gives the space and the range of a target. The rule takes the spaces
/// in the order of their first target, and for each space:
///
/// - `judge` gets the ranges of all targets in that space together;
/// - on a refusal, the result is the first target of that space that
///   `judge` refuses alone;
/// - when `judge` refuses no target alone, the result is the first
///   target of that space, with the joint refusal.
pub(in crate::runtime) fn first_refused<T, R>(
    targets: &[T],
    key: impl Fn(&T) -> (AddressSpaceId, ByteRange),
    mut judge: impl FnMut(AddressSpaceId, &[ByteRange]) -> Option<R>,
) -> Option<(&T, R)> {
    let mut judged: Vec<AddressSpaceId> = Vec::new();
    for first in targets {
        let (space, _) = key(first);
        if judged.contains(&space) {
            continue;
        }
        judged.push(space);
        let in_space: Vec<(&T, ByteRange)> = targets
            .iter()
            .map(|t| (t, key(t)))
            .filter(|&(_, (s, _))| s == space)
            .map(|(t, (_, range))| (t, range))
            .collect();
        let ranges: Vec<ByteRange> = in_space.iter().map(|&(_, range)| range).collect();
        let Some(joint) = judge(space, &ranges) else {
            continue;
        };
        let alone = in_space
            .iter()
            .find_map(|&(t, range)| judge(space, &[range]).map(|refusal| (t, refusal)));
        return Some(alone.unwrap_or((first, joint)));
    }
    None
}

/// Stores `bytes` to the register word at `range` of `mem`. On an error, the
/// device keeps its state.
fn store_register(mem: &mut GuestMemory, range: ByteRange, bytes: &[u8]) -> Result<(), MemError> {
    let mut store = StagingMemory::new();
    store.stage(StagedWrite::new(range, bytes));
    let drained = store.drain_into(mem);
    store.clear();
    drained.map(drop)
}

/// Whether `mem` takes a write of `bytes` to `range` from a hypercall answer.
///
/// A register word takes a store that its device rule accepts. The regions
/// judge any other write.
fn takes_hypervisor_write(mem: &GuestMemory, range: ByteRange, bytes: &[u8]) -> bool {
    if !mem.is_register(range.start().raw(), range.length()) {
        return mem.validate_write(range, bytes.len()).is_ok();
    }
    let mut store = StagingMemory::new();
    store.stage(StagedWrite::new(range, bytes));
    let checked = store.check_drain(mem);
    store.clear();
    checked.is_ok()
}

/// The first effect of a hypercall answer that `mem` does not take, or `None`
/// when `mem` takes them all.
///
/// The function judges each write against the state before the answer. An
/// earlier register store can change what a device rule accepts. So `mem`
/// takes one register store of an answer and refuses a second one, as a
/// commit batch does.
pub(super) fn refused_answer_effect<'a>(
    mem: &GuestMemory,
    effects: &'a [Effect],
) -> Option<&'a Effect> {
    let mut stored = false;
    effects.iter().find(|effect| {
        let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
            return true;
        };
        let register = mem.is_register(range.start().raw(), range.length());
        let second = register && std::mem::replace(&mut stored, true);
        second || !takes_hypervisor_write(mem, *range, bytes.bytes())
    })
}

impl Runtime {
    /// Checks `targets` against the register files before any of them
    /// lands, and returns the stop when a file cannot settle them.
    ///
    /// On `Some`, the runtime keeps its first [`UnsettledHostWrite`], and
    /// the caller must land none of `targets`. On `None`, every file
    /// settles them.
    ///
    /// # Panics
    ///
    /// Panics if a target names a space that does not exist.
    pub(in crate::runtime) fn latch_unsettled(
        &mut self,
        targets: &[HostWriteTarget],
    ) -> Option<UnsettledHostWrite> {
        let stop = unsettled_target(&self.memory, &self.spaces, targets)?;
        self.unsettled_host_write.get_or_insert(stop);
        Some(stop)
    }

    /// The count of cleared reservations that a host write returned, or
    /// `None` when the write landed nothing.
    ///
    /// A register file that could not settle the write has stopped the
    /// run ([`UnsettledHostWrite`]). The caller holds any other refusal
    /// impossible, and `why` says why. A debug build panics on it. A
    /// release build logs `site` as an invariant break, and the caller
    /// continues as for a write that landed nothing.
    pub(super) fn landed_or_stopped(
        &mut self,
        written: Result<usize, MemError>,
        site: &'static str,
        why: &str,
    ) -> Option<usize> {
        match written {
            Ok(cleared) => Some(cleared),
            Err(MemError::RegisterChangeUnsettled { .. } | MemError::OwnedByDevice { .. }) => None,
            Err(err) => {
                debug_assert!(false, "{why}: {err}");
                self.lv2_host.log_invariant_break(
                    site,
                    format_args!("{why}: {err}; the host write landed nothing"),
                );
                None
            }
        }
    }

    /// The first host write that a register file could not settle, or
    /// `None` when no host write was refused that way.
    pub fn unsettled_host_write(&self) -> Option<UnsettledHostWrite> {
        self.unsettled_host_write
    }

    /// Writes `bytes` to `range` in `space` on behalf of `writer`, and
    /// returns the count of reservations the clear sweep dropped.
    ///
    /// `exempt` names the one unit that keeps its reservation. The
    /// host passes it for a write it makes on that unit's behalf, such as
    /// an LV2 out-parameter. A mechanism with no unit behind it, such as
    /// the RSX, passes `None` and exempts nobody. A DMA landing also passes
    /// `None`: a put clears the reservation of its own issuer. A PPU
    /// thread drops its reservation when it makes a system call, so the
    /// exemption keeps nothing for that call's out-parameters.
    /// [PPC-Book2 p:10 s:1.7.3.1] a store by another processor
    /// or mechanism into the granule loses the reservation.
    ///
    /// A sibling-view replication carries whatever its own writer
    /// carries, because every view of a segment names one granule: a
    /// store replicates with its emitter, and a DMA landing with `None`.
    /// A seed carries `None`, because no unit stored -- the host copied
    /// the segment in.
    ///
    /// A write of [`HostWriter::Hypervisor`] to a register word runs the
    /// word's device rule, as a store of a guest unit does. The function
    /// refuses the write of any other mechanism to a register word.
    ///
    /// # Errors
    ///
    /// - The [`MemError`] of `StagingMemory::drain_into` for a refused store
    ///   of the hypervisor to a register word. The runtime keeps no
    ///   [`UnsettledHostWrite`] for it, so the caller must report it.
    /// - The [`MemError`] that `GuestMemory::apply_commit` rejects any other
    ///   write with.
    /// - [`MemError::OwnedByDevice`] when a device owns a byte of any other
    ///   write, or [`MemError::RegisterChangeUnsettled`] when a register
    ///   file cannot settle it. Unless `writer` is
    ///   [`HostWriter::Placement`], the runtime then keeps an
    ///   [`UnsettledHostWrite`], and the next step stops the run.
    ///
    /// A refused write changes nothing else:
    ///
    /// - it lands no bytes;
    /// - it sweeps no reservation;
    /// - it drops no predecoded code;
    /// - it leaves no trace record.
    pub(super) fn host_write(
        &mut self,
        writer: HostWriter,
        space: AddressSpaceId,
        range: ByteRange,
        bytes: &[u8],
        exempt: Option<UnitId>,
    ) -> Result<usize, MemError> {
        let (mem, _) = super::spaces::resolve_commit_targets(
            &mut self.memory,
            &mut self.reservations,
            &mut self.spaces,
            space,
        );
        if writer == HostWriter::Hypervisor && mem.is_register(range.start().raw(), range.length())
        {
            store_register(mem, range, bytes)?;
            let cleared = self.record_host_write(writer, space, range, exempt);
            if let Some(tap) = self.tap.as_deref_mut() {
                tap.write(space.raw(), range.start().raw(), bytes);
            }
            return Ok(cleared);
        }
        let (addr, len) = (range.start().raw(), range.length());
        // A write that the regions refuse ends no window, so the regions
        // judge it first.
        mem.validate_write(range, bytes.len())?;
        let owned = mem.owned_in(addr, len);
        let unsettled = owned
            .map(|(_, real)| real)
            .or_else(|| mem.unsettled_by(&[range], &[]));
        if let Some(register_file) = unsettled {
            let owners = refusing_files(mem, &[range], register_file);
            // The driver owns a placement and gets the refusal, so a
            // placement stops nothing.
            if writer != HostWriter::Placement {
                self.unsettled_host_write.get_or_insert(UnsettledHostWrite {
                    writer,
                    space,
                    addr,
                    register_file,
                    owners,
                });
            }
            return Err(match owned {
                Some((addr, real)) => MemError::OwnedByDevice { addr, real, owners },
                None => MemError::RegisterChangeUnsettled {
                    real: register_file,
                    addr,
                },
            });
        }
        mem.apply_commit(range, bytes)?;
        self.keep_host_mask_write(space, range);
        let cleared = self.record_host_write(writer, space, range, exempt);
        if let Some(tap) = self.tap.as_deref_mut() {
            tap.write(space.raw(), range.start().raw(), bytes);
        }
        Ok(cleared)
    }

    /// Runs the steps of [`Self::host_write`] that follow the landing of
    /// its bytes, except the tap, and returns the count of reservations
    /// the clear sweep dropped.
    ///
    /// The caller landed the bytes over `range` in `space` itself, and
    /// reports them to the tap where they land. A caller whose bytes have no
    /// known value makes no report. The steps are the clear sweep, the drop
    /// of predecoded code, the observation and the trace record.
    pub(super) fn record_host_write(
        &mut self,
        writer: HostWriter,
        space: AddressSpaceId,
        range: ByteRange,
        exempt: Option<UnitId>,
    ) -> usize {
        let (_, reservations) = super::spaces::resolve_commit_targets(
            &mut self.memory,
            &mut self.reservations,
            &mut self.spaces,
            space,
        );
        let (addr, len) = (range.start().raw(), range.length());
        let cleared = reservations.clear_covering(addr, len, exempt);
        // A write by another mechanism changes what the next fetch must
        // see once the modification sequence runs, as a store does.
        // [PPC-Book2 p:11 s:1.8]
        self.drop_predecoded_code(addr, len);
        // The push precedes the mode gate below: a FaultDriven run
        // writes no trace record and still publishes this entry. A
        // placement is the driver's write between steps, so it belongs
        // to no step's record.
        if writer != HostWriter::Placement {
            self.observations.host_writes.push(HostWrite {
                writer,
                space,
                range,
            });
        }
        if self.mode != RuntimeMode::FaultDriven {
            // Both casts narrow to the record's u32 fields: the landed
            // range lies inside one region, a region spans a 32-bit
            // guest address space, and the table holds one entry per
            // registered unit.
            debug_assert!(
                len <= u64::from(u32::MAX) && cleared <= u32::MAX as usize,
                "host write at {addr:#x}+{len:#x} clearing {cleared} reservations \
                 exceeds the trace record's u32 fields",
            );
            self.trace.record(&TraceRecord::HostWrite {
                writer,
                space: space.raw(),
                addr,
                len: len as u32,
                reservations_cleared: cleared as u32,
            });
        }
        cleared
    }

    /// Drops every unit's predecoded code over `[addr, addr + len)`.
    ///
    /// The drop ignores the address space: a unit in another space
    /// re-decodes words that did not change, which costs one fetch and
    /// changes no result.
    pub(super) fn drop_predecoded_code(&mut self, addr: u64, len: u64) {
        for unit in self.registry.code_caches_mut() {
            unit.invalidate_code(addr, len);
        }
    }

    /// Places `bytes` over `range` in `space`, and returns the count of
    /// reservations the clear sweep dropped.
    ///
    /// This is the write the program driving the runtime makes on its
    /// own account, and the trace names it
    /// [`HostWriter::Placement`]. No unit is behind it, so the clear
    /// sweep exempts nobody. The tap and the trace see it;
    /// [`crate::StepObservations::host_writes`] does not, because it
    /// belongs to no step.
    ///
    /// # Errors
    ///
    /// Returns the [`MemError`] that guest memory refuses the write with.
    /// A refused placement lands nothing and stops nothing.
    /// [`MemError::RegisterChangeUnsettled`] names a register file that
    /// cannot settle the placement, and a later step still runs.
    ///
    /// # Panics
    ///
    /// Panics if `space` is not a live address space.
    ///
    /// Panics in a debug build when the bytes land inside a shared
    /// view. A release build logs
    /// `runtime.place_bytes_targets_shared_view` instead.
    pub fn place_bytes(
        &mut self,
        space: AddressSpaceId,
        range: ByteRange,
        bytes: &[u8],
    ) -> Result<usize, MemError> {
        let cleared = self.host_write(HostWriter::Placement, space, range, bytes, None)?;
        self.wake_reservation_lost_waiters();
        self.guard_unreplicated_write(
            "runtime.place_bytes_targets_shared_view",
            "placement",
            "a placement",
            space,
            range,
        );
        Ok(cleared)
    }
}

#[cfg(test)]
#[path = "tests/host_write_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/host_write_register_tests.rs"]
mod register_tests;

#[cfg(test)]
#[path = "tests/host_write_settle_tests.rs"]
mod settle_tests;

#[cfg(test)]
#[path = "tests/host_write_all_or_none_tests.rs"]
mod all_or_none_tests;

#[cfg(test)]
#[path = "tests/host_write_first_refused_tests.rs"]
mod first_refused_tests;

#[cfg(test)]
#[path = "tests/place_bytes_tests.rs"]
mod place_bytes_tests;

#[cfg(test)]
#[path = "tests/published_step_records_tests.rs"]
mod published_step_records_tests;

#[cfg(test)]
#[path = "tests/write_invalidation_tests.rs"]
mod write_invalidation_tests;

#[cfg(test)]
#[path = "tests/owned_host_write_tests.rs"]
mod owned_tests;

#[cfg(test)]
#[path = "tests/owned_host_write_count_tests.rs"]
mod owned_count_tests;

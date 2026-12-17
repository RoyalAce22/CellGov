//! Pending shared-write batch awaiting commit.
//!
//! [`StagingMemory`] preserves the order in which [`StagingMemory::stage`]
//! is called and applies writes in that order at [`StagingMemory::drain_into`]
//! time. It does not sort, deduplicate, or otherwise interpret the writes;
//! emission-order determinism (the "ordering key" the rest of the runtime
//! relies on for `sync_state_hash`) is the caller's invariant. Overlap
//! policy is "last-staged-wins" by plain in-order overwrite.
//!
//! Zero-length staged writes are accepted: their region is resolved like
//! any other write, so a zero-length write to a `ReadWrite` region is a
//! no-op and a zero-length write to a reserved region still faults with
//! [`MemError::ReservedWrite`]. Region resolution at an exact boundary
//! address picks the region whose base equals that address (half-open
//! `[base, end)` intuition).
//!
//! A faulting step commits nothing: the runtime calls [`StagingMemory::clear`]
//! before draining when the originating step yielded a fault.

use crate::guest::RegisterSettlement;
use crate::guest::{BatchDryRun, GuestMemory, MemError};
use crate::range::ByteRange;

const INLINE_BYTES: usize = 16;

/// Bytes held by a staged write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StagedBytes {
    /// Small payload stored with the staging entry.
    Inline {
        /// Fixed storage for a small payload.
        buf: [u8; INLINE_BYTES],
        /// Number of initialized bytes in `buf`.
        len: u8,
    },
    /// Large payload that requires heap storage.
    Heap(Vec<u8>),
}

impl StagedBytes {
    /// Copy `bytes`, using inline storage when possible.
    #[inline]
    pub fn from_slice(bytes: &[u8]) -> Self {
        if bytes.len() <= INLINE_BYTES {
            let mut buf = [0; INLINE_BYTES];
            buf[..bytes.len()].copy_from_slice(bytes);
            Self::Inline {
                buf,
                len: bytes.len() as u8,
            }
        } else {
            Self::Heap(bytes.to_vec())
        }
    }

    /// Borrow the staged payload.
    #[inline]
    pub fn as_slice(&self) -> &[u8] {
        match self {
            Self::Inline { buf, len } => &buf[..*len as usize],
            Self::Heap(bytes) => bytes,
        }
    }

    /// Number of bytes in the payload.
    #[inline]
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    /// Whether the payload has no bytes.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A single staged write awaiting commit.
///
/// `bytes.len() as u64 == range.length()` is the caller's invariant; drain
/// rechecks it and rejects the whole batch on mismatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedWrite {
    /// Target byte range in committed memory.
    pub range: ByteRange,
    /// Bytes to deposit into `range` at commit time.
    pub bytes: StagedBytes,
}

impl StagedWrite {
    /// Construct a staged write, storing small payloads inline.
    #[inline]
    pub fn new(range: ByteRange, bytes: &[u8]) -> Self {
        Self {
            range,
            bytes: StagedBytes::from_slice(bytes),
        }
    }
}

/// A buffer of staged writes pending commit.
#[derive(Debug, Default, Clone)]
pub struct StagingMemory {
    pending: Vec<StagedWrite>,
}

impl StagingMemory {
    /// Construct an empty staging buffer.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a staged write. Stage order equals application order.
    #[inline]
    pub fn stage(&mut self, write: StagedWrite) {
        self.pending.push(write);
    }

    /// Number of writes currently buffered.
    #[inline]
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    /// Whether the buffer is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Discard every staged write without applying any.
    #[inline]
    pub fn clear(&mut self) {
        self.pending.clear();
    }

    /// Check every pending write against `target` via
    /// [`GuestMemory::settle_batch`], and return the register words that
    /// the drain installs, or the first refusal. The check changes neither
    /// the staging buffer nor `target`.
    ///
    /// The check refuses the batch at its second register store with
    /// [`MemError::SecondRegisterStore`].
    fn validate_pending(&self, target: &GuestMemory) -> Result<RegisterSettlement, MemError> {
        target.settle_batch(&self.pending)
    }

    /// Run the check of [`Self::drain_into`] against `target` without the
    /// drain. The check changes neither the staging buffer nor `target`.
    ///
    /// # Errors
    ///
    /// Returns the [`MemError`] that [`Self::drain_into`] returns for the
    /// same buffer and `target`.
    pub fn check_drain(&self, target: &GuestMemory) -> Result<(), MemError> {
        self.validate_pending(target).map(drop)
    }

    /// Run the check of [`Self::check_drain`] as though the writes of
    /// `aliases[i]` landed at the same time as the staged write at index
    /// `i`. The check changes neither the staging buffer nor `target`.
    ///
    /// An alias is a write that the drain does not make, such as a sibling
    /// view of a staged write. The check judges each staged write together
    /// with its aliases, in stage order. A register store sees the bytes of
    /// the earlier aliases.
    ///
    /// # Errors
    ///
    /// Returns the [`MemError`] of [`Self::check_drain`]. An alias gives
    /// [`MemError::OwnedByDevice`] and [`MemError::RegisterChangeUnsettled`]
    /// as a staged write does.
    pub fn check_drain_with_aliases(
        &self,
        target: &GuestMemory,
        aliases: &[Vec<StagedWrite>],
    ) -> Result<(), MemError> {
        target.settle_batch_with(&self.pending, aliases).map(drop)
    }

    /// Run the check of [`Self::check_drain`], and return the register
    /// files and the DMA windows of `target` as the drain leaves them.
    /// The check changes neither the staging buffer nor `target`.
    ///
    /// # Errors
    ///
    /// Returns the [`MemError`] of [`Self::check_drain`].
    pub fn dry_run_drain<'a>(&self, target: &'a GuestMemory) -> Result<BatchDryRun<'a>, MemError> {
        target.dry_run_after(&self.pending)
    }

    /// The staged writes, in stage order.
    #[inline]
    pub fn writes(&self) -> &[StagedWrite] {
        &self.pending
    }

    /// Apply every staged write to `target` in stage order, draining the buffer.
    ///
    /// Atomic: validation runs once over the whole batch via
    /// `Self::validate_pending`; on any failure both the staging buffer
    /// and `target` are untouched.
    ///
    /// # Reservation clear-sweep contract
    ///
    /// Successful drain commits bytes to main memory but does **not**
    /// fire the reservation clear-sweep. Every caller must clear any
    /// `ReservationTable` entries that overlap the committed ranges
    /// (per [PPC-Book2 p:23 s:3.3.2] lock-line reservation semantics)
    /// or cross-unit `LL/SC` will silently lose the snoop.
    ///
    /// # Errors
    ///
    /// Returns the [`MemError`] that validation returns for the first
    /// write that it refuses.
    pub fn drain_into(&mut self, target: &mut GuestMemory) -> Result<usize, MemError> {
        self.drain_into_observed(target, |_, _| {})
    }

    /// Drain like [`Self::drain_into`] and hand each applied write to `observe`.
    ///
    /// On a refused batch, the drain calls `observe` for no write. The
    /// caller has the reservation clear-sweep obligation that
    /// [`Self::drain_into`] names.
    ///
    /// # Errors
    ///
    /// Returns the same [`MemError`] as [`Self::drain_into`].
    pub fn drain_into_observed(
        &mut self,
        target: &mut GuestMemory,
        observe: impl FnMut(ByteRange, &[u8]),
    ) -> Result<usize, MemError> {
        self.drain_with_aliases_observed(target, &[], observe)
    }

    /// Drain like [`Self::drain_into_observed`], and land the writes of
    /// `aliases[i]` just after the staged write at index `i`.
    ///
    /// The check is [`Self::check_drain_with_aliases`], and the regions
    /// must accept each alias under [`GuestMemory::validate_write`]. A
    /// write and its aliases land at one time, so a later write sees the
    /// bytes of both. `observe` gets each staged write and each alias, in
    /// the order that they land.
    ///
    /// # Errors
    ///
    /// Returns the [`MemError`] of [`Self::check_drain_with_aliases`], or
    /// of [`GuestMemory::validate_write`] for an alias. On an error, the
    /// drain lands nothing and calls `observe` for no write.
    pub fn drain_with_aliases_observed(
        &mut self,
        target: &mut GuestMemory,
        aliases: &[Vec<StagedWrite>],
        mut observe: impl FnMut(ByteRange, &[u8]),
    ) -> Result<usize, MemError> {
        let settled = target.settle_batch_with(&self.pending, aliases)?;
        for alias in aliases.iter().flatten() {
            target.validate_write(alias.range, alias.bytes.len())?;
        }
        let count = self.pending.len();
        for (at, w) in self.pending.drain(..).enumerate() {
            target.apply_settled(&w).expect(
                "settle_batch ran validate_write on each write that apply_settled writes, \
                 so this Err path is structurally unreachable",
            );
            observe(w.range, w.bytes.as_slice());
            for alias in aliases.get(at).into_iter().flatten() {
                target
                    .apply_validated(alias.range, alias.bytes.as_slice())
                    .expect("the drain ran validate_write on each alias before the first write");
                observe(alias.range, alias.bytes.as_slice());
            }
        }
        target.install_settlement(settled);
        Ok(count)
    }
}

impl Drop for StagingMemory {
    fn drop(&mut self) {
        // Skip during an active unwind so a double-panic does not abort.
        if std::thread::panicking() {
            return;
        }
        debug_assert!(
            self.pending.is_empty(),
            "StagingMemory dropped with {} pending writes -- the commit pipeline must call \
             drain_into() or clear() before the buffer is released",
            self.pending.len()
        );
    }
}

#[cfg(test)]
#[path = "tests/staging_tests.rs"]
mod tests;

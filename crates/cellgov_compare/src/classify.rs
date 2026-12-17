//! Divergence classifier: maps each [`ByteDivergence`] to a known
//! class or `Unclassified`.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::observation::{Observation, CODE_REGION_NAME};
use crate::observation_compare::ByteDivergence;

pub use cellgov_ps3_abi::format::elf::ELF_HEADER_SIZE;

/// Classified shape of a single byte-divergence run.
///
/// [McKeeman1998 p:101 s:Differential Testing] Two implementations may
/// differ and both be correct where the value is unspecified or
/// implementation-defined; the non-semantic classes below name the
/// byte ranges where that holds for the two runners.
///
/// Display strings are part of the on-disk fixture wire form
/// (`compare_report.txt`, `NOTES.md`); pinned by
/// `divergence_class_display_strings_are_stable`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    thiserror::Error,
    strum::VariantArray,
)]
#[serde(rename_all = "snake_case")]
pub enum DivergenceClass {
    /// Bytes inside the loaded ELF header. Non-semantic; the running
    /// program never reads them.
    #[error("ElfHeader")]
    ElfHeader,
    /// Bytes inside the `sys_process_param_t` struct's load location.
    /// Non-semantic; both runners read the parsed fields via internal
    /// state, not by re-reading the loaded bytes.
    #[error("SysProcParam")]
    SysProcParam,
    /// Bytes inside an HLE OPD trampoline slot. Non-semantic: the two
    /// backends resolve the same import to different code addresses,
    /// so the slot values cannot agree byte-for-byte. Every touched
    /// 4-byte slot must hold, in both observations, a pointer inside
    /// [`HLE_OPD_POINTER_WINDOW`]; anything else classifies
    /// `Unclassified`.
    ///
    /// Not verified: that each slot's pointer targets the
    /// functionally-equivalent import on both sides. That attestation
    /// belongs to the import-binding layer, which the byte comparison
    /// cannot see.
    #[error("HleOpdSlot")]
    HleOpdSlot,
    /// Bytes of an LV2 sync-primitive kernel handle. The value is an
    /// ABI-opaque kernel-allocated id consumed only through
    /// sync-primitive syscalls, so per-runner values differ (the two
    /// kernels run independent allocators) while every read resolves
    /// to the same logical sync object. A handle is recognised two
    /// ways: by a struct layout that proves the slot holds one
    /// (`sys_lwmutex_t::sleep_queue`, `sys_lwcond_t::lwcond_queue`,
    /// populated into `sync_primitive_id_ranges`), or by the 4-byte
    /// word carrying each runner's allocator shape on its side
    /// ([`kernel_handle_pair`](crate::sync_primitive_scan::kernel_handle_pair)),
    /// which covers the by-value handles a title stores anywhere.
    #[error("SyncPrimitiveId")]
    SyncPrimitiveId,
    /// Bytes that derive from the console identity, such as the served
    /// MAC address or the dispatcher identity data. Two runs that serve
    /// different identities hold different bytes here. The class is not
    /// non-semantic: guest code can branch on an identity value.
    #[error("Identity")]
    Identity,
    /// No populated context range contained this divergence run.
    /// Counted in the byte-parity Pending bucket and enumerated in
    /// `cross_runner_summary.json`'s `unclassified_runs`.
    #[error("Unclassified")]
    Unclassified,
}

impl DivergenceClass {
    /// True for classes whose bytes are known not to influence
    /// guest-observable behavior. [`Identity`](Self::Identity) and the
    /// [`Unclassified`](Self::Unclassified) catch-all return false.
    ///
    /// [Martignoni2009 p:126 s:2] A deviation confined to state no
    /// guest instruction can observe cannot change the emulated
    /// program's execution.
    pub fn is_non_semantic(&self) -> bool {
        self.parity_bucket() == ParityBucket::NonSemantic
    }

    pub(crate) fn parity_bucket(&self) -> ParityBucket {
        match self {
            Self::ElfHeader | Self::SysProcParam | Self::HleOpdSlot | Self::SyncPrimitiveId => {
                ParityBucket::NonSemantic
            }
            Self::Identity => ParityBucket::Identity,
            Self::Unclassified => ParityBucket::Unclassified,
        }
    }
}

/// The byte-parity counter a [`DivergenceClass`] adds its bytes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParityBucket {
    /// Bytes no guest instruction can observe.
    NonSemantic,
    /// Console-identity bytes, which guest code can branch on.
    Identity,
    /// Bytes no class explains.
    Unclassified,
}

/// Pre-computed guest-address ranges the classifier checks for
/// containment.
///
/// All entries must be pairwise non-overlapping;
/// [`debug_assert_disjoint`](Self::debug_assert_disjoint) checks this
/// in debug builds only. [`classify`] does not depend on that check for
/// the identity ranges.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassifierContext {
    /// Guest-address range of the loaded ELF header, or `None` until
    /// a populator slice supplies it.
    pub elf_header_range: Option<Range<u64>>,
    /// Guest-address range of the `sys_process_param_t` struct's load
    /// location, or `None` until a populator slice supplies it.
    pub sys_proc_param_range: Option<Range<u64>>,
    /// Guest-address ranges of HLE OPD trampoline slots (primary
    /// table, variable stubs, FNID-walker-patched sibling tables).
    /// Empty until a populator slice fills them in.
    pub hle_opd_ranges: Vec<Range<u64>>,
    /// Guest-address ranges of LV2 sync-primitive handle slots. Each
    /// range covers exactly the 4-byte handle field, never the rest
    /// of the sync-primitive struct. Empty until a populator slice
    /// fills it in.
    pub sync_primitive_id_ranges: Vec<Range<u64>>,
    /// Guest-address ranges that hold console-identity bytes.
    pub identity_ranges: Vec<Range<u64>>,
}

/// Errors from [`ClassifierContext::from_observation`]. Only fires
/// on synthetic / malformed observations; real PRX/ELF inputs
/// satisfy the size and overflow preconditions.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ClassifierContextError {
    /// Observation has no region named `CODE_REGION_NAME`.
    #[error("observation lacks the {CODE_REGION_NAME:?} region")]
    MissingCodeRegion,
    /// The `code` region carries fewer than `ELF_HEADER_SIZE` bytes,
    /// so an ELF-header range past end-of-data would be constructed.
    #[error("{CODE_REGION_NAME:?} region carries {len} bytes (< ELF_HEADER_SIZE = {needed})")]
    ShortCodeRegion {
        /// Actual region data length.
        len: usize,
        /// Required minimum (`ELF_HEADER_SIZE`).
        needed: usize,
    },
    /// `region.addr + ELF_HEADER_SIZE` overflows u64.
    #[error("code region addr 0x{addr:016x} + ELF_HEADER_SIZE overflows u64")]
    RegionEndOverflow {
        /// The region's base address.
        addr: u64,
    },
}

impl ClassifierContext {
    /// Build a context with only `elf_header_range` populated from
    /// the observation's `"code"` region; the fuller context is
    /// built from EBOOT bytes by real boots.
    ///
    /// # Errors
    ///
    /// Returns [`ClassifierContextError`] if the observation has no
    /// `"code"` region, that region is shorter than [`ELF_HEADER_SIZE`],
    /// or the region's address+ELF_HEADER_SIZE overflows.
    pub fn from_observation(obs: &Observation) -> Result<Self, ClassifierContextError> {
        let code = obs
            .memory_regions
            .iter()
            .find(|r| r.name == CODE_REGION_NAME)
            .ok_or(ClassifierContextError::MissingCodeRegion)?;
        if code.data.len() < ELF_HEADER_SIZE {
            return Err(ClassifierContextError::ShortCodeRegion {
                len: code.data.len(),
                needed: ELF_HEADER_SIZE,
            });
        }
        let end = code
            .addr
            .checked_add(ELF_HEADER_SIZE as u64)
            .ok_or(ClassifierContextError::RegionEndOverflow { addr: code.addr })?;
        let ctx = Self {
            elf_header_range: Some(code.addr..end),
            sys_proc_param_range: None,
            hle_opd_ranges: Vec::new(),
            sync_primitive_id_ranges: Vec::new(),
            identity_ranges: Vec::new(),
        };
        ctx.debug_assert_disjoint();
        Ok(ctx)
    }

    /// Panic in debug builds if any populated range is inverted
    /// (`start > end`) or if two populated ranges overlap.
    pub fn debug_assert_disjoint(&self) {
        #[cfg(debug_assertions)]
        {
            let mut all: Vec<(&str, &Range<u64>)> = Vec::new();
            if let Some(r) = &self.elf_header_range {
                all.push(("elf_header_range", r));
            }
            if let Some(r) = &self.sys_proc_param_range {
                all.push(("sys_proc_param_range", r));
            }
            for r in &self.hle_opd_ranges {
                all.push(("hle_opd_ranges", r));
            }
            for r in &self.sync_primitive_id_ranges {
                all.push(("sync_primitive_id_ranges", r));
            }
            for r in &self.identity_ranges {
                all.push(("identity_ranges", r));
            }
            for (n, r) in &all {
                assert!(
                    r.start <= r.end,
                    "ClassifierContext range {n} is inverted: {r:?}"
                );
            }
            for i in 0..all.len() {
                for j in (i + 1)..all.len() {
                    let (na, ra) = all[i];
                    let (nb, rb) = all[j];
                    assert!(
                        ra.end <= rb.start || rb.end <= ra.start,
                        "ClassifierContext ranges overlap: {na} {ra:?} vs {nb} {rb:?}"
                    );
                }
            }
        }
    }
}

/// Guest-pointer window an HLE OPD slot value must stay inside: user
/// memory above the 64 KiB floor and below the 1 GiB user boundary.
/// The test reads slot bytes out of two runners' memory dumps, so the
/// upper bound admits both placements. CellGov trampolines sit low
/// (0x01xx_xxxx). The comparison runner resolves its imports into
/// segments mapped at the 0x3000_0000 user window. The window still
/// refuses zero, kernel-space values, and non-pointer data.
pub const HLE_OPD_POINTER_WINDOW: Range<u32> = 0x0001_0000..0x4000_0000;

/// True iff every 4-byte slot overlapping `[start, end)` carries, in
/// both regions' bytes, a pointer inside [`HLE_OPD_POINTER_WINDOW`].
/// Slots that fall outside either region's data refuse rather than
/// waive, as does an empty range (a zero-length divergence is a
/// caller bug and must not classify as anything waivable). See
/// [`DivergenceClass::HleOpdSlot`] for what this does not attest.
fn hle_opd_slots_equivalent(start: u64, end: u64, region_addr: u64, a: &[u8], b: &[u8]) -> bool {
    if start >= end {
        return false;
    }
    let mut slot = start & !3;
    while slot < end {
        let Some(rel) = slot.checked_sub(region_addr) else {
            return false;
        };
        let off = rel as usize;
        let (Some(a4), Some(b4)) = (a.get(off..off + 4), b.get(off..off + 4)) else {
            return false;
        };
        let av = u32::from_be_bytes(a4.try_into().expect("4-byte slice"));
        let bv = u32::from_be_bytes(b4.try_into().expect("4-byte slice"));
        if !HLE_OPD_POINTER_WINDOW.contains(&av) || !HLE_OPD_POINTER_WINDOW.contains(&bv) {
            return false;
        }
        slot += 4;
    }
    true
}

/// Classify a single byte-divergence run by full containment in one
/// of `ctx`'s named ranges. Partial overlap returns `Unclassified`.
///
/// The identity ranges take precedence over every other class:
///
/// - A run that one identity range holds whole is `Identity`.
/// - A run that shares only some of its bytes with an identity range is
///   `Unclassified`.
///
/// `region_addr` is the `addr` field of the [`NamedMemoryRegion`] the
/// divergence belongs to; `a_data` / `b_data` are the two
/// observations' byte images of that region. The `HleOpdSlot` class
/// additionally requires the structural slot checks on
/// [`DivergenceClass::HleOpdSlot`].
///
/// # Panics
///
/// In debug, on `div.length == 0` (see [`ByteDivergence::length`])
/// or guest-range arithmetic overflow.
///
/// [`NamedMemoryRegion`]: crate::observation::NamedMemoryRegion
pub fn classify(
    div: &ByteDivergence,
    region_addr: u64,
    ctx: &ClassifierContext,
    a_data: &[u8],
    b_data: &[u8],
) -> DivergenceClass {
    debug_assert!(div.length > 0, "ByteDivergence::length must be >= 1");
    let start = region_addr
        .checked_add(div.offset)
        .expect("region_addr + div.offset overflows u64");
    let end = start
        .checked_add(div.length)
        .expect("div range end overflows u64");

    // Identity ranges go first, so an overlap that the debug-only
    // disjointness check misses never counts identity bytes as
    // non-semantic.
    if ctx
        .identity_ranges
        .iter()
        .any(|r| r.start <= start && end <= r.end)
    {
        return DivergenceClass::Identity;
    }
    if ctx
        .identity_ranges
        .iter()
        .any(|r| r.start < end && start < r.end)
    {
        return DivergenceClass::Unclassified;
    }
    for (range, class) in [
        (&ctx.elf_header_range, DivergenceClass::ElfHeader),
        (&ctx.sys_proc_param_range, DivergenceClass::SysProcParam),
    ] {
        if let Some(r) = range.as_ref() {
            if r.start <= start && end <= r.end {
                return class;
            }
        }
    }
    for r in &ctx.hle_opd_ranges {
        if r.start <= start && end <= r.end {
            return if hle_opd_slots_equivalent(start, end, region_addr, a_data, b_data) {
                DivergenceClass::HleOpdSlot
            } else {
                DivergenceClass::Unclassified
            };
        }
    }
    for r in &ctx.sync_primitive_id_ranges {
        if r.start <= start && end <= r.end {
            return DivergenceClass::SyncPrimitiveId;
        }
    }
    if let Some((a, b)) = word_pair_containing(start, end, region_addr, a_data, b_data) {
        if crate::sync_primitive_scan::kernel_handle_pair(a, b).is_some() {
            return DivergenceClass::SyncPrimitiveId;
        }
    }
    DivergenceClass::Unclassified
}

/// The aligned 4-byte word `[start, end)` lies inside, read from both
/// regions, or `None` when the run crosses a word boundary or either
/// region does not hold the word.
///
/// A run is a maximal span of differing bytes, so one differing word
/// whose middle byte happens to agree arrives as two runs; both land
/// on the same word and classify alike.
fn word_pair_containing(
    start: u64,
    end: u64,
    region_addr: u64,
    a: &[u8],
    b: &[u8],
) -> Option<(u32, u32)> {
    if start >= end {
        return None;
    }
    let word = start & !3;
    if (end - 1) & !3 != word {
        return None;
    }
    let off = word.checked_sub(region_addr)? as usize;
    let a4 = a.get(off..off + 4)?;
    let b4 = b.get(off..off + 4)?;
    Some((
        u32::from_be_bytes(a4.try_into().expect("4-byte slice")),
        u32::from_be_bytes(b4.try_into().expect("4-byte slice")),
    ))
}

#[cfg(test)]
#[path = "tests/classify_tests.rs"]
mod tests;

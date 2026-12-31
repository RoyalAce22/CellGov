//! Committed guest memory belongs to the commit pipeline.
//! Execution units stage writes for that pipeline.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::range::ByteRange;

/// Page-size class of a region. Informational; no page-granular protection
/// is enforced by the region map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageSize {
    /// 4 KiB.
    Page4K,
    /// 64 KiB; default for PS3 LV2 user memory.
    Page64K,
    /// 1 MiB.
    Page1M,
}

/// Access mode of a region. Commit-boundary checks consult this to decide
/// whether a read or write faults and which fault variant to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionAccess {
    /// Reads return stored bytes; writes via `apply_commit` succeed.
    ReadWrite,
    /// Reads return zero and bump `provisional_read_count`; writes fault
    /// with [`MemError::ReservedWrite`].
    ReservedZeroReadable,
    /// Reads return `None` (treated as unmapped); writes fault with
    /// [`MemError::ReservedWrite`].
    ReservedStrict,
}

const RESET_PAGE_BITS: u32 = 12;
const RESET_PAGE_SIZE: usize = 1 << RESET_PAGE_BITS;

/// Bitmap of touched [`RESET_PAGE_SIZE`]-byte pages within a region.
#[derive(Debug, Clone, Default)]
struct DirtyPages {
    bits: Vec<u64>,
}

impl DirtyPages {
    fn new(num_pages: usize) -> Self {
        Self {
            bits: vec![0u64; num_pages.div_ceil(64)],
        }
    }

    #[inline]
    fn mark_range(&mut self, first_page: usize, last_page_incl: usize) {
        let mut p = first_page;
        while p <= last_page_incl {
            self.bits[p >> 6] |= 1u64 << (p & 63);
            p += 1;
        }
    }

    fn for_each_set<F: FnMut(usize)>(&self, mut f: F) {
        for (word_idx, &word) in self.bits.iter().enumerate() {
            let mut w = word;
            while w != 0 {
                let bit = w.trailing_zeros() as usize;
                f((word_idx << 6) + bit);
                w &= w - 1;
            }
        }
    }

    #[inline]
    fn clear(&mut self) {
        self.bits.fill(0);
    }
}

/// The incremental half of [`GuestMemory::content_hash`] for one
/// region: one term per page, their sum, and the pages written since the
/// terms were last brought up to date.
#[derive(Debug, Clone)]
struct PageHashes {
    /// Term of each page: 0 for an all-zero page, else a mix of the
    /// region base, the page index and the page bytes.
    terms: Arc<Vec<u64>>,
    /// Sum of `terms`, mod 2^64.
    acc: u64,
    /// Pages written since `terms` was last brought up to date.
    stale: DirtyPages,
}

impl PageHashes {
    fn new(num_pages: usize) -> Self {
        Self {
            terms: Arc::new(vec![0u64; num_pages]),
            acc: 0,
            stale: DirtyPages::new(num_pages),
        }
    }

    /// Bring every stale page's term up to date; O(stale pages).
    fn refresh(&mut self, region: &Region) {
        let len = region.backing.len();
        let mut pages = Vec::new();
        self.stale.for_each_set(|p| pages.push(p));
        if pages.is_empty() {
            return;
        }
        let terms = Arc::make_mut(&mut self.terms);
        for p in pages {
            let off = p << RESET_PAGE_BITS;
            let end = (off + RESET_PAGE_SIZE).min(len);
            let new = page_term(region.base, p, &region.backing.slice(off..end));
            self.acc = self.acc.wrapping_sub(terms[p]).wrapping_add(new);
            terms[p] = new;
        }
        self.stale.clear();
    }
}

/// Words in one page, each 8 bytes read little-endian.
const PAGE_WORDS: usize = RESET_PAGE_SIZE / 8;

/// The SplitMix64 seed of [`PAGE_KEYS`], distinct from the PPU state
/// hash's seed.
const PAGE_KEY_SEED: u64 = 0x6365_6c6c_6d65_6d31;

/// Multilinear keys of the page digest: one additive key, then one per
/// word. Key `i` is SplitMix64 output `2i` in its high half and output
/// `2i + 1` in its low half.
const PAGE_KEYS: [u128; PAGE_WORDS + 1] = {
    let mut keys = [0u128; PAGE_WORDS + 1];
    let mut state = PAGE_KEY_SEED;
    let mut i = 0;
    while i < keys.len() {
        let mut halves = [0u64; 2];
        let mut h = 0;
        while h < 2 {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            halves[h] = z ^ (z >> 31);
            h += 1;
        }
        keys[i] = ((halves[0] as u128) << 64) | halves[1] as u128;
        i += 1;
    }
    keys
};

/// Multilinear-128 digest of one page: the high half of
/// `PAGE_KEYS[0] + sum PAGE_KEYS[i + 1] * word_i` (mod 2^128) over the
/// page's words, a short last page read as zero-padded.
///
/// The construction and its collision bound are the PPU state hash's:
/// two distinct pages give one digest with a probability of at most
/// 2^-64 over the key draw.
fn page_digest(bytes: &[u8]) -> u64 {
    let mut acc = PAGE_KEYS[0];
    for (key, chunk) in PAGE_KEYS[1..].iter().zip(bytes.chunks(8)) {
        let mut word = [0u8; 8];
        word[..chunk.len()].copy_from_slice(chunk);
        acc = acc.wrapping_add(key.wrapping_mul(u128::from(u64::from_le_bytes(word))));
    }
    (acc >> 64) as u64
}

/// The contribution of one page to its region's sum: 0 for an all-zero
/// page, so an unwritten page and a page written back to zeros agree.
///
/// The term mixes the region base and the page index with the page's
/// digest, so two pages that exchange contents change the sum. The
/// SplitMix64 finalizer makes the term non-linear in its inputs, since
/// the terms are added.
fn page_term(region_base: u64, page: usize, bytes: &[u8]) -> u64 {
    if bytes.iter().all(|&b| b == 0) {
        return 0;
    }
    let mut h = crate::hash::Fnv1aHasher::new();
    h.write(&region_base.to_le_bytes());
    h.write(&(page as u64).to_le_bytes());
    h.write(&page_digest(bytes).to_le_bytes());
    let mut z = h.finish();
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A single contiguous guest memory region.
///
/// A clone shares the bytes. A later write copies the whole region, or, for a
/// region [in pieces](Self::in_pieces), only the pieces that it reaches.
#[derive(Debug, Clone)]
pub struct Region {
    base: u64,
    backing: Backing,
    label: &'static str,
    page_size: PageSize,
    access: RegionAccess,
    /// Whether the region is caching-inhibited storage. The flag is
    /// independent of `access`.
    caching_inhibited: bool,
    dirty_pages: DirtyPages,
    /// The label and access of the reserved region that
    /// [`GuestMemory::map_window`] carved this region from, or `None`
    /// when this region is no window.
    window: Option<(&'static str, RegionAccess)>,
}

impl Region {
    /// Construct a zero-filled `ReadWrite` region.
    #[inline]
    pub fn new(base: u64, size: usize, label: &'static str, page_size: PageSize) -> Self {
        Self::with_access(base, size, label, page_size, RegionAccess::ReadWrite)
    }

    /// Construct a zero-filled region with an explicit access mode.
    #[inline]
    pub fn with_access(
        base: u64,
        size: usize,
        label: &'static str,
        page_size: PageSize,
        access: RegionAccess,
    ) -> Self {
        Self::over(base, Backing::flat(size), label, page_size, access)
    }

    /// Construct a zero-filled `ReadWrite` region whose bytes are in pieces
    /// of 1 MiB from `base`.
    ///
    /// A piece takes host memory from its first write of a byte other than
    /// zero until a reset. Each other piece reads as zeros. A view of the
    /// region holds one piece at most.
    #[inline]
    pub fn in_pieces(base: u64, size: usize, label: &'static str, page_size: PageSize) -> Self {
        let access = RegionAccess::ReadWrite;
        Self::over(base, Backing::pieces(size), label, page_size, access)
    }

    #[inline]
    fn over(
        base: u64,
        backing: Backing,
        label: &'static str,
        page_size: PageSize,
        access: RegionAccess,
    ) -> Self {
        let num_pages = backing.len().div_ceil(RESET_PAGE_SIZE);
        Self {
            base,
            backing,
            label,
            page_size,
            access,
            caching_inhibited: false,
            dirty_pages: DirtyPages::new(num_pages),
            window: None,
        }
    }

    /// The same region, marked caching-inhibited.
    ///
    /// The PPE refuses some accesses to caching-inhibited storage with an
    /// alignment interrupt. A [`RegionView`] carries the attribute to the
    /// execution unit, and the execution unit decides.
    #[inline]
    #[must_use]
    pub fn with_caching_inhibited(mut self) -> Self {
        self.caching_inhibited = true;
        self
    }

    /// Whether the region is caching-inhibited storage.
    #[inline]
    pub fn is_caching_inhibited(&self) -> bool {
        self.caching_inhibited
    }

    /// A copy that shares no bytes with this region, so each of the two can
    /// be [reset](Self::reset_for_reuse) while the other lives.
    ///
    /// The call copies the written pages of a region in one run, or each
    /// stored piece of a region [in pieces](Self::in_pieces).
    /// [`GuestMemory::from_regions`] takes the copy with its contents.
    #[must_use]
    pub fn deep_copy(&self) -> Self {
        Self {
            backing: self.backing.deep_copy(&self.dirty_pages),
            ..self.clone()
        }
    }

    /// Make every byte of the region zero again.
    ///
    /// A region in one run zeros the 4 KiB pages written since the last
    /// reset, in O(touched pages). A region [in pieces](Self::in_pieces)
    /// drops its pieces, in O(number of pieces).
    ///
    /// # Panics
    ///
    /// Panics if a clone shares the bytes of the region, unless the region
    /// is [in pieces](Self::in_pieces).
    pub fn reset_for_reuse(&mut self) {
        self.backing.reset(&self.dirty_pages);
        self.dirty_pages.clear();
    }

    /// Access mode.
    #[inline]
    pub fn access(&self) -> RegionAccess {
        self.access
    }

    /// Base guest address.
    #[inline]
    pub fn base(&self) -> u64 {
        self.base
    }

    /// Size in bytes.
    #[inline]
    pub fn size(&self) -> u64 {
        self.backing.len() as u64
    }

    /// Diagnostic label (e.g. `"flat"`, `"user_heap"`, `"stack"`).
    #[inline]
    pub fn label(&self) -> &'static str {
        self.label
    }

    /// Page-size class.
    #[inline]
    pub fn page_size(&self) -> PageSize {
        self.page_size
    }

    /// Every byte of the region.
    ///
    /// The call copies the bytes of a region [in pieces](Self::in_pieces)
    /// that is larger than one piece, and borrows those of any other region.
    #[inline]
    pub fn bytes(&self) -> Cow<'_, [u8]> {
        self.backing.slice(0..self.backing.len())
    }

    /// Exclusive end address, saturating at `u64::MAX`.
    #[inline]
    fn end(&self) -> u64 {
        self.base.saturating_add(self.size())
    }

    #[inline]
    fn contains(&self, addr: u64, length: u64) -> bool {
        match addr.checked_add(length) {
            Some(end) => addr >= self.base && end <= self.end(),
            None => false,
        }
    }
}

/// A region as an execution unit sees it during one step.
///
/// `provisional` is `Some` for a [`RegionAccess::ReservedZeroReadable`]
/// region and names the memory that logs reads of it, so a unit's raw
/// slice reads still reach [`GuestMemory::note_provisional_read`].
#[derive(Debug, Clone, Copy)]
pub struct RegionView<'a> {
    /// Base guest address: the address the unit's instructions use.
    pub base: u64,
    /// The memory's own address of `base`. It differs from `base` only
    /// in a view a translating unit builds at an effective address.
    pub real: u64,
    /// Backing bytes.
    pub bytes: &'a [u8],
    /// Where a read of this view is logged, if it is provisional.
    pub provisional: Option<&'a GuestMemory>,
    /// The region's label when its access mode refuses writes.
    pub write_refused_by: Option<&'static str>,
    /// Whether the region is caching-inhibited storage.
    pub caching_inhibited: bool,
    /// Whether a caching-inhibited store's alignment interrupt precedes
    /// the view's write refusal. A translating unit sets it on a view of
    /// a page that refuses stores and whose page table entry has its
    /// change bit set.
    pub store_alignment_first: bool,
}

impl<'a> RegionView<'a> {
    /// A cacheable `ReadWrite` view: reads are ordinary and unlogged.
    #[inline]
    pub const fn plain(base: u64, bytes: &'a [u8]) -> Self {
        Self {
            base,
            real: base,
            bytes,
            provisional: None,
            write_refused_by: None,
            caching_inhibited: false,
            store_alignment_first: false,
        }
    }

    /// Log a read of `len` bytes at `ea` if this view is provisional. The
    /// log holds the memory's own address.
    #[inline]
    pub fn note_read(&self, ea: u64, len: u32) {
        if let Some(mem) = self.provisional {
            mem.note_provisional_read(self.real_of(ea), u64::from(len));
        }
    }

    /// The memory's own address of `ea`, a byte of this view.
    #[inline]
    pub fn real_of(&self, ea: u64) -> u64 {
        self.real.wrapping_add(ea.wrapping_sub(self.base))
    }
}

/// The pieces of one view that hold no owned byte and no unsourced byte, in
/// address order.
///
/// `owned` holds `(start, end, owner)` ranges sorted by start, as
/// [`GuestMemory`] keeps them.
struct KnownPieces<'a, 'o> {
    /// The part of the view that the iterator gives next.
    rest: Option<RegionView<'a>>,
    owned: &'o [(u64, u64, u64)],
    unsourced: &'o [UnsourcedSpan],
}

impl<'a> Iterator for KnownPieces<'a, '_> {
    type Item = RegionView<'a>;

    fn next(&mut self) -> Option<RegionView<'a>> {
        // Each pass gives a piece or moves `rest` past a range of either
        // list, so the loop runs at most once for each range and once more.
        loop {
            let view = self.rest.take()?;
            let (lo, hi) = (view.base, view.base + view.bytes.len() as u64);
            let owned = self.owned.iter().find(|&&(s, e, _)| s < hi && lo < e);
            let owned = owned.map(|&(s, e, _)| (s, e));
            let unsourced = unsourced::first_hole(self.unsourced, lo, hi);
            let Some((start, end)) = owned.into_iter().chain(unsourced).min() else {
                return Some(view);
            };
            self.rest = (end < hi).then(|| piece_of(&view, end, hi));
            if lo < start {
                return Some(piece_of(&view, lo, start));
            }
        }
    }
}

/// The piece `[lo, hi)` of `view`, which holds it.
fn piece_of<'a>(view: &RegionView<'a>, lo: u64, hi: u64) -> RegionView<'a> {
    let (from, to) = ((lo - view.base) as usize, (hi - view.base) as usize);
    RegionView {
        base: lo,
        real: view.real_of(lo),
        bytes: &view.bytes[from..to],
        ..*view
    }
}

/// One distinct provisional read since the previous drain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProvisionalRead {
    /// Guest address of the first byte read.
    pub addr: u64,
    /// Bytes read.
    pub len: u32,
    /// Reads of exactly this `(addr, len)` since the previous drain.
    pub hits: u32,
}

/// Committed globally visible guest memory.
#[derive(Debug, Clone)]
pub struct GuestMemory {
    regions: Vec<Region>,
    /// One entry per region, in the order of `regions`.
    page_hashes: RefCell<Vec<PageHashes>>,
    /// `None` iff a successful commit has happened since the last
    /// computation. Errors leave it untouched.
    cached_hash: Cell<Option<u64>>,
    /// Count of reads that hit a [`RegionAccess::ReservedZeroReadable`]
    /// region. [`Self::provisional_read_count()`] names what changes it.
    provisional_read_count: Cell<u64>,
    /// Provisional reads since the previous
    /// [`drain_provisional_reads`](Self::drain_provisional_reads),
    /// keyed `(addr, len)`. Bounded by the distinct addresses one step
    /// touches, provided the runtime drains it every step.
    provisional_reads: RefCell<BTreeMap<(u64, u32), u32>>,
    /// The keys of `provisional_reads` in note order, so
    /// [`Self::rewind_provisional_reads`] can take back the newest.
    /// Every clear of the log also clears the journal.
    provisional_journal: RefCell<Vec<(u64, u32)>>,
    /// Set while [`Self::with_reads_unlogged`] runs; a provisional read
    /// then logs nothing.
    reads_unlogged: Cell<bool>,
    /// The memory refuses every access below this address; see
    /// [`Self::unmap_below`].
    unmapped_below: u64,
    /// Code spans `[start, end)`, sorted, none touching another; see
    /// [`Self::declare_code`].
    code_spans: Vec<(u64, u64)>,
    /// When set, the memory refuses a fetch outside `code_spans`; see
    /// [`Self::restrict_fetch`].
    fetch_restricted: bool,
    /// Read-only spans `[start, end)`, sorted, none touching another; see
    /// [`Self::declare_read_only`].
    read_only_spans: Vec<(u64, u64)>,
    /// When set, the memory refuses a write in `read_only_spans`; see
    /// [`Self::protect_read_only`].
    read_only_protected: bool,
    /// MFC-unmapped spans `[start, end)`, sorted, none touching another;
    /// see [`Self::declare_mfc_unmapped`].
    mfc_unmapped_spans: Vec<(u64, u64)>,
    /// Unmodelled spans `[start, end)`, sorted, none overlapping another;
    /// see [`Self::declare_unmodelled`].
    unmodelled_spans: Vec<(u64, u64)>,
    /// Words of the unmodelled spans that a source gives, sorted by real
    /// address and then by reader; see [`Self::declare_sourced_word`].
    sourced_words: Vec<SourcedWord>,
    /// Register files of the unmodelled spans; see
    /// [`Self::declare_registers`].
    register_files: Vec<RegisterFile>,
    /// The readers of the register words, sorted by real address and then
    /// by reader; see [`Self::declare_register_reader`].
    register_readers: Vec<RegisterReader>,
    /// The writers of the register words, sorted by real address and then
    /// by store; see [`Self::declare_register_writer`].
    register_writers: Vec<RegisterWriter>,
    /// The bytes that the devices own, as `(start, end, owner)` with the
    /// real address of the first word of the owner's register file, sorted.
    /// The words of the files give them, so the content hash leaves them
    /// out; see [`Self::declare_register_owner`].
    owned_ranges: Vec<(u64, u64, u64)>,
    /// The guest time at which the memory counts its moving register words.
    /// The runtime gives it from its own clocks, so the content hash leaves
    /// it out; see [`Self::set_register_tick`].
    register_tick: RegisterTick,
    /// The DMA windows of the devices, each with its generation; see
    /// [`Self::apply_dma_window_change`].
    dma_windows: BTreeMap<DmaWindow, u64>,
    /// The last generation that the memory gave a DMA window. Each new
    /// generation is 1 more, so no two windows share one.
    dma_clock: u64,
    /// The bytes that a write left with no known value, sorted, none
    /// overlapping another; see [`Self::mark_unsourced`].
    unsourced_spans: Vec<UnsourcedSpan>,
}

/// Diagnostic context for an out-of-region access.
///
/// Carried by [`MemError::Unmapped`] so a fault at `0xB0000000` can name
/// "between `user_heap` and `rsx`" rather than just "out of bounds".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaultContext {
    /// Faulting guest address.
    pub addr: u64,
    /// Label of the mapped region with the greatest base `<= addr`, if
    /// any.
    ///
    /// A range that starts inside a region and runs past its end faults
    /// with `addr` still mapped, and this names the region `addr` sits
    /// in rather than one below it.
    pub nearest_below: Option<&'static str>,
    /// Label of the nearest mapped region whose base is `> addr`, if any.
    pub nearest_above: Option<&'static str>,
}

impl std::fmt::Display for FaultContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unmapped access at 0x{:016x}", self.addr)?;
        match (self.nearest_below, self.nearest_above) {
            (Some(b), Some(a)) => write!(f, " (between {b} and {a})"),
            (Some(b), None) => write!(f, " (after {b})"),
            (None, Some(a)) => write!(f, " (before {a})"),
            (None, None) => Ok(()),
        }
    }
}

/// Why a `GuestMemory` operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MemError {
    /// Byte buffer's length disagrees with the range's length.
    #[error("byte buffer length disagrees with range length")]
    LengthMismatch,
    /// Two regions' address ranges overlap.
    #[error("overlapping address ranges")]
    OverlappingRegions,
    /// A region's `base + size` runs past the end of the address space.
    ///
    /// Distinct from [`MemError::OverlappingRegions`]: nothing is in the
    /// way, the region simply does not fit.
    #[error("region at 0x{base:016x} of {size} bytes runs past the end of the address space")]
    RegionOverflow {
        /// Base address of the rejected region.
        base: u64,
        /// Size in bytes of the rejected region.
        size: u64,
    },
    /// No region has exactly the base and size a removal named.
    #[error("no region at 0x{base:016x} of {size} bytes to remove")]
    NoSuchRegion {
        /// Base address the removal named.
        base: u64,
        /// Size in bytes the removal named.
        size: u64,
    },
    /// The mapped regions do not hold the range as its access needs.
    ///
    /// - A read or a write needs each byte in some region.
    /// - A window needs the whole range in one region.
    #[error("{0}")]
    Unmapped(FaultContext),
    /// Write targeted a non-`ReadWrite` region.
    #[error("write into reserved region {region} at 0x{addr:016x}")]
    ReservedWrite {
        /// Faulting guest address.
        addr: u64,
        /// Reserved region's label.
        region: &'static str,
    },
    /// Read targeted a `ReservedStrict` region.
    #[error("read of reserved-strict region {region} at 0x{addr:016x}")]
    ReservedStrictRead {
        /// Faulting guest address.
        addr: u64,
        /// Reserved region's label.
        region: &'static str,
    },
    /// A sourced word at an address that is not an aligned word of one
    /// unmodelled span; see [`GuestMemory::declare_sourced_word`].
    #[error(
        "no aligned word of one unmodelled span at real 0x{real:016x} \
         for a source for the reader 0x{reader:016x}"
    )]
    SourcedWordUnheld {
        /// The real address of the word.
        real: u64,
        /// The effective address of the instruction that reads it.
        reader: u64,
    },
    /// A second sourced word for one word and reader; see
    /// [`GuestMemory::declare_sourced_word`].
    #[error(
        "the sourced word at real 0x{real:016x} for the reader 0x{reader:016x} is declared twice"
    )]
    SourcedWordRepeated {
        /// The real address of the word.
        real: u64,
        /// The effective address of the instruction that reads it.
        reader: u64,
    },
    /// A sourced word at the address of a register word; see
    /// [`GuestMemory::declare_sourced_word`].
    #[error(
        "the word at real 0x{real:016x} for a source for the reader 0x{reader:016x} \
         is a register word already"
    )]
    SourcedWordRegistered {
        /// The real address of the word.
        real: u64,
        /// The effective address of the instruction that reads it.
        reader: u64,
    },
    /// A register word at an address that is not an aligned word of one
    /// unmodelled span; see [`GuestMemory::declare_registers`].
    #[error("no aligned word of one unmodelled span at real 0x{real:016x} for a register word")]
    RegisterWordUnheld {
        /// The real address of the word.
        real: u64,
    },
    /// A second declaration of one register word; see
    /// [`GuestMemory::declare_registers`].
    #[error("the register word at real 0x{real:016x} is declared twice")]
    RegisterWordRepeated {
        /// The real address of the word.
        real: u64,
    },
    /// A register word at the address of a sourced word; see
    /// [`GuestMemory::declare_registers`].
    #[error("the word at real 0x{real:016x} for a register word is a sourced word already")]
    RegisterWordSourced {
        /// The real address of the word.
        real: u64,
    },
    /// A register word whose value has a bit outside its known bits; see
    /// [`GuestMemory::declare_registers`].
    #[error("the register word at real 0x{real:016x} has a value bit outside its known bits")]
    RegisterValueOutsideKnown {
        /// The real address of the word.
        real: u64,
    },
    /// A register file with a line and no word, whose line no lowest word
    /// can name; see [`GuestMemory::declare_registers_with_line`].
    #[error("a register file with a line declares no register word")]
    RegisterLineWithoutWords,
    /// A reader or writer declaration at an address that holds no register
    /// word; see [`GuestMemory::declare_register_reader`] and
    /// [`GuestMemory::declare_register_writer`].
    #[error("no register word at real 0x{real:016x} for a reader or a writer")]
    NoRegisterWord {
        /// The real address that the declaration names.
        real: u64,
    },
    /// A second declaration of one reader of a register word; see
    /// [`GuestMemory::declare_register_reader`].
    #[error(
        "the instruction at 0x{reader:016x} is declared twice as a reader \
         of the register word at real 0x{real:016x}"
    )]
    RegisterReaderRepeated {
        /// The real address of the word.
        real: u64,
        /// The effective address of the instruction that reads it.
        reader: u64,
    },
    /// A second declaration of one writer of a register word; see
    /// [`GuestMemory::declare_register_writer`].
    #[error(
        "the store instruction at 0x{store:016x} is declared twice as a writer \
         of the register word at real 0x{real:016x}"
    )]
    RegisterWriterRepeated {
        /// The real address of the word.
        real: u64,
        /// The effective address of the store instruction.
        store: u64,
    },
    /// A store to a register word that the device refuses.
    #[error("the device refuses a store to the register word at real 0x{real:016x}")]
    RegisterStoreRefused {
        /// The real address of the word.
        real: u64,
    },
    /// The second register store of one batch.
    ///
    /// The commit judges each register store against the words before the
    /// batch, so it cannot judge the second one.
    #[error(
        "the store to the register word at real 0x{real:016x} is the second \
         register store of its batch"
    )]
    SecondRegisterStore {
        /// The real address of the word that the second store reaches.
        real: u64,
    },
    /// A write that ends the generation of a DMA window that a register
    /// file cannot settle ([`crate::RegisterExpiry`]).
    #[error(
        "the write at real 0x{addr:016x} changes a DMA window that the register \
         file at real 0x{real:016x} cannot settle"
    )]
    RegisterChangeUnsettled {
        /// The real address of the first word of the file.
        real: u64,
        /// The real address of the write's first byte.
        addr: u64,
    },
    /// An owner declaration whose declared words give owned bytes that the
    /// owner cannot name ([`crate::OwnedBytes::Unnamed`]); see
    /// [`GuestMemory::declare_register_owner`].
    #[error(
        "the owner of the register file at real 0x{real:016x} cannot name \
         the bytes that its declared words give"
    )]
    RegisterOwnerUnnamed {
        /// The real address of the first word of the file.
        real: u64,
    },
    /// An access to a byte that a device owns ([`crate::RegisterOwned`]).
    /// The device writes the byte with no guest instruction behind the
    /// write, so its value is not known.
    #[error(
        "the byte at real 0x{addr:016x} is owned by the device of the register \
         file at real 0x{real:016x} (owners: {owners})"
    )]
    OwnedByDevice {
        /// The real address of the first owned byte of the access.
        addr: u64,
        /// The real address of the first word of the lowest file that owns
        /// the byte.
        real: u64,
        /// The number of register files that own the byte. The number is
        /// more than 1 when the owned ranges of two files overlap.
        owners: u32,
    },
    /// A read of an unsourced byte; see [`GuestMemory::mark_unsourced`].
    #[error("not modelled: the value of the byte at real 0x{addr:016x}, where {origin}")]
    Unsourced {
        /// The real address of the first unsourced byte of the read.
        addr: u64,
        /// The write that left the byte.
        origin: UnsourcedOrigin,
    },
    /// A change of the DMA windows of a device that a register file cannot
    /// settle ([`crate::RegisterExpiry`]).
    #[error(
        "the DMA window change of bus {bus} device {device} ends a generation that the \
         register file at real 0x{real:016x} cannot settle"
    )]
    RegisterWindowChangeUnsettled {
        /// The real address of the first word of the file.
        real: u64,
        /// The bus of the device that the change names.
        bus: u64,
        /// The device that the change names.
        device: u64,
    },
}

impl GuestMemory {
    /// Construct a fresh `GuestMemory` with a single `"flat"` region at base 0.
    #[inline]
    pub fn new(size: usize) -> Self {
        Self::from_regions(vec![Region::new(0, size, "flat", PageSize::Page64K)])
            .expect("single region at base 0 is always non-overlapping")
    }

    /// # Errors
    ///
    /// Returns [`MemError::OverlappingRegions`] if any two regions' address
    /// ranges overlap, or [`MemError::RegionOverflow`] if one runs past the
    /// end of the address space. Empty input is allowed; every read then
    /// faults.
    pub fn from_regions(mut regions: Vec<Region>) -> Result<Self, MemError> {
        regions.sort_by_key(|r| r.base());
        for r in &regions {
            // `Region::end` saturates, so an overflowing region would
            // otherwise be admitted with its tail silently unaddressable.
            if r.base().checked_add(r.size()).is_none() {
                return Err(MemError::RegionOverflow {
                    base: r.base(),
                    size: r.size(),
                });
            }
        }
        for pair in regions.windows(2) {
            if pair[0].end() > pair[1].base() {
                return Err(MemError::OverlappingRegions);
            }
        }
        // A region cloned out of a written memory arrives with dirty
        // pages; they start stale so their terms join the sum.
        let page_hashes = regions
            .iter()
            .map(|r| {
                let mut h = PageHashes::new(r.backing.len().div_ceil(RESET_PAGE_SIZE));
                h.stale.bits.clone_from(&r.dirty_pages.bits);
                h
            })
            .collect();
        Ok(Self {
            regions,
            page_hashes: RefCell::new(page_hashes),
            cached_hash: Cell::new(None),
            provisional_read_count: Cell::new(0),
            provisional_reads: RefCell::new(BTreeMap::new()),
            provisional_journal: RefCell::new(Vec::new()),
            reads_unlogged: Cell::new(false),
            unmapped_below: 0,
            code_spans: Vec::new(),
            fetch_restricted: false,
            read_only_spans: Vec::new(),
            read_only_protected: false,
            mfc_unmapped_spans: Vec::new(),
            unmodelled_spans: Vec::new(),
            sourced_words: Vec::new(),
            register_files: Vec::new(),
            register_readers: Vec::new(),
            register_writers: Vec::new(),
            owned_ranges: Vec::new(),
            register_tick: RegisterTick(0),
            dma_windows: BTreeMap::new(),
            dma_clock: 0,
            unsourced_spans: Vec::new(),
        })
    }

    /// Remove the region that starts at `base` and spans `size` bytes,
    /// with its contents.
    ///
    /// # Errors
    ///
    /// Returns [`MemError::NoSuchRegion`] when no region has exactly that
    /// base and size; the call then removes nothing.
    pub fn remove_region(&mut self, base: u64, size: usize) -> Result<(), MemError> {
        let Some(idx) = self
            .regions
            .iter()
            .position(|r| r.base() == base && r.size() == size as u64)
        else {
            return Err(MemError::NoSuchRegion {
                base,
                size: size as u64,
            });
        };
        self.regions.remove(idx);
        self.end_unsourced(base, size as u64);
        self.page_hashes.get_mut().remove(idx);
        self.cached_hash.set(None);
        Ok(())
    }

    /// Reads that have hit a `ReservedZeroReadable` region. The count
    /// persists across `clone()` and a drain.
    /// [`Self::rewind_provisional_reads`] lowers it;
    /// construction and [`Self::reset_for_reuse`] reset it.
    #[inline]
    pub fn provisional_read_count(&self) -> u64 {
        self.provisional_read_count.get()
    }

    /// Record one provisional read in the running count and the
    /// since-last-drain log.
    ///
    /// Inside [`Self::with_reads_unlogged`], it records nothing.
    ///
    /// A read of 4 GiB or more logs its length as `u32::MAX`, the
    /// trace record's field width, so the overflow stays visible.
    pub fn note_provisional_read(&self, addr: u64, len: u64) {
        if self.reads_unlogged.get() {
            return;
        }
        let len = u32::try_from(len).unwrap_or(u32::MAX);
        self.provisional_read_count
            .set(self.provisional_read_count.get().saturating_add(1));
        let mut log = self.provisional_reads.borrow_mut();
        let hits = log.entry((addr, len)).or_insert(0);
        *hits = hits.saturating_add(1);
        self.provisional_journal.borrow_mut().push((addr, len));
    }

    /// Take back the provisional reads noted since
    /// [`Self::provisional_read_count`] was `count`, newest first.
    ///
    /// A unit calls this when it drops an attempt that it runs again, so
    /// the log holds only the rerun's reads. A drain clears the journal,
    /// so a rewind takes back only reads noted after the last drain.
    pub fn rewind_provisional_reads(&self, count: u64) {
        let mut journal = self.provisional_journal.borrow_mut();
        let mut log = self.provisional_reads.borrow_mut();
        while self.provisional_read_count.get() > count {
            let Some(key) = journal.pop() else {
                return;
            };
            if let Some(hits) = log.get_mut(&key) {
                *hits -= 1;
                if *hits == 0 {
                    log.remove(&key);
                }
            }
            self.provisional_read_count
                .set(self.provisional_read_count.get() - 1);
        }
    }

    /// Take the provisional reads logged since the previous drain, in
    /// `(addr, len)` order. The running count is untouched.
    pub fn drain_provisional_reads(&self) -> Vec<ProvisionalRead> {
        let mut log = self.provisional_reads.borrow_mut();
        if log.is_empty() {
            return Vec::new();
        }
        self.provisional_journal.borrow_mut().clear();
        std::mem::take(&mut *log)
            .into_iter()
            .map(|((addr, len), hits)| ProvisionalRead { addr, len, hits })
            .collect()
    }

    /// Run `f` over this memory with provisional-read logging off.
    ///
    /// Inside `f`, a read of a [`RegionAccess::ReservedZeroReadable`]
    /// region still returns zeros. It adds nothing to
    /// [`Self::provisional_read_count`] or to the log that
    /// [`Self::drain_provisional_reads`] takes. A host observer reads
    /// through this, so the reads that the runtime reports stay the
    /// guest's own.
    pub fn with_reads_unlogged<R>(&self, f: impl FnOnce(&Self) -> R) -> R {
        struct Restore<'a>(&'a Cell<bool>, bool);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.0.set(self.1);
            }
        }
        let _restore = Restore(&self.reads_unlogged, self.reads_unlogged.replace(true));
        f(self)
    }

    /// Every region as a [`RegionView`], in base-address order.
    ///
    /// The views leave out these bytes:
    /// - the bytes below the floor that [`Self::unmap_below`] sets. A
    ///   region wholly below the floor has no view;
    /// - the bytes that a device owns ([`crate::RegisterOwned`]). A
    ///   region with owned bytes inside it has a view on each side of them;
    /// - the unsourced bytes ([`Self::mark_unsourced`]), in the same way.
    ///
    /// A read-only span of a protected memory is a view of its own that
    /// refuses writes as [`READ_ONLY`], or as its region when the region
    /// already refuses them.
    ///
    /// A region [in pieces](Region::in_pieces) has a view for each piece.
    pub fn region_views(&self) -> impl Iterator<Item = RegionView<'_>> {
        self.region_views_in(0, u64::MAX)
    }

    /// The views of [`Self::region_views`], without those of the regions and
    /// the pieces of a region that hold no byte of `[start, end)`.
    ///
    /// The views are not clipped to the range.
    pub fn region_views_in(&self, start: u64, end: u64) -> impl Iterator<Item = RegionView<'_>> {
        let floor = self.unmapped_below;
        let owned = self.owned_ranges.as_slice();
        let held = self
            .regions
            .iter()
            .filter(move |r| start < end && r.base() < end && start < r.end());
        let views = held.flat_map(move |r| {
            let skip = usize::try_from(floor.saturating_sub(r.base())).unwrap_or(usize::MAX);
            let runs = r.backing.runs(skip..usize::MAX);
            runs.map(move |(offset, bytes)| {
                let base = r.base() + offset as u64;
                RegionView {
                    base,
                    real: base,
                    bytes,
                    provisional: (r.access() == RegionAccess::ReservedZeroReadable).then_some(self),
                    write_refused_by: (r.access() != RegionAccess::ReadWrite).then_some(r.label()),
                    caching_inhibited: r.caching_inhibited,
                    store_alignment_first: false,
                }
            })
            .filter(move |view| view.base < end && start < view.base + view.bytes.len() as u64)
        });
        views
            .flat_map(move |view| KnownPieces {
                rest: Some(view),
                owned,
                unsourced: &self.unsourced_spans,
            })
            .flat_map(move |view| self.read_only_pieces(view))
    }

    /// The smallest range `[start, end)` that holds every window that
    /// [`Self::map_window`] carved, or `None` when the memory holds no window.
    pub fn window_span(&self) -> Option<(u64, u64)> {
        let mut windows = self.regions.iter().filter(|r| r.window.is_some());
        let first = windows.next()?;
        let last = windows.next_back().unwrap_or(first);
        Some((first.base, last.end()))
    }

    /// Every window that [`Self::map_window`] carved, as `[start, end)`,
    /// in base-address order.
    pub fn window_ranges(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.regions
            .iter()
            .filter(|r| r.window.is_some())
            .map(|r| (r.base, r.end()))
    }

    /// Number of 4 KiB pages currently marked dirty across every region.
    /// O(bitmap words), not O(pages).
    pub fn dirty_page_count(&self) -> u64 {
        self.regions
            .iter()
            .map(|r| {
                r.dirty_pages
                    .bits
                    .iter()
                    .map(|w| u64::from(w.count_ones()))
                    .sum::<u64>()
            })
            .sum()
    }

    /// Sum of every region's size in bytes. Gaps between regions are not counted.
    #[inline]
    pub fn size(&self) -> u64 {
        self.regions.iter().map(|r| r.size()).sum()
    }

    /// Iterate every region in base-address order.
    pub fn regions(&self) -> impl Iterator<Item = &Region> {
        self.regions.iter()
    }

    /// Return the highest exclusive end of the regions that the window
    /// `[addr, addr + size)` intersects, or `None` when it intersects
    /// none.
    ///
    /// The answer is:
    ///
    /// - `None` for an empty window;
    /// - `Some(u64::MAX)` when `addr + size` overflows, because a window
    ///   that runs past the address space is never claimable.
    pub fn committed_overlap_end(&self, addr: u64, size: u64) -> Option<u64> {
        if size == 0 {
            return None;
        }
        let Some(end) = addr.checked_add(size) else {
            return Some(u64::MAX);
        };
        self.regions
            .iter()
            .filter(|r| r.base() < end && addr < r.end())
            .map(Region::end)
            .max()
    }

    /// Whether a byte of `[base, base + len)` lies in a caching-inhibited
    /// region. An empty range holds no byte, even at an address inside a
    /// region. A range that runs past the top of the address space stops
    /// there and does not wrap to address 0.
    pub fn touches_caching_inhibited(&self, base: u64, len: u64) -> bool {
        let end = base.saturating_add(len);
        len != 0
            && self
                .regions
                .iter()
                .any(|r| r.caching_inhibited && r.base() < end && base < r.end())
    }

    /// Byte slice of the region at base 0, or an empty slice if none exists.
    ///
    /// Auxiliary regions (stack, reserved RSX/SPU ranges) are not visible
    /// through this accessor; use [`GuestMemory::read`] or iterate
    /// [`GuestMemory::regions`]. The slice of a region
    /// [in pieces](Region::in_pieces) holds its first piece.
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        match self.regions.first() {
            Some(r) if r.base() == 0 => r.backing.first_run(),
            _ => &[],
        }
    }

    /// Resolve a read across adjacent regions.
    ///
    /// The part in each `ReservedZeroReadable` region logs its own provisional
    /// read when read logging is enabled.
    ///
    /// Facts: `hw.ppu.storage.virtual_page_mapping`.
    fn resolve_read(&self, range: ByteRange) -> Result<Cow<'_, [u8]>, MemError> {
        let start = range.start().raw();
        let length = range.length();
        let span = self
            .region_span(start, length)
            .map_err(|_| MemError::Unmapped(self.fault_context(start)))?;
        let regions = &self.regions[span];
        if let Some(region) = regions
            .iter()
            .find(|r| r.access == RegionAccess::ReservedStrict)
        {
            return Err(MemError::ReservedStrictRead {
                addr: start.max(region.base()),
                region: region.label(),
            });
        }
        if let Some(owned) = self.owned_error(start, length) {
            return Err(owned);
        }
        if let Some((addr, origin)) = self.unsourced_byte(start, length) {
            return Err(MemError::Unsourced { addr, origin });
        }
        let end = start + length;
        let mut pieces = regions.iter().map(|r| {
            let (at, piece_end) = (start.max(r.base()), end.min(r.end()));
            if r.access == RegionAccess::ReservedZeroReadable {
                self.note_provisional_read(at, piece_end - at);
            }
            let offset = (at - r.base()) as usize;
            r.backing.slice(offset..offset + (piece_end - at) as usize)
        });
        if let [_] = regions {
            return Ok(pieces.next().unwrap_or_default());
        }
        let mut whole = Vec::with_capacity(length as usize);
        pieces.for_each(|piece| whole.extend_from_slice(&piece));
        Ok(Cow::Owned(whole))
    }

    /// Read guest bytes, returning `None` on any error from [`Self::read_checked`].
    pub fn read(&self, range: ByteRange) -> Option<Cow<'_, [u8]>> {
        self.resolve_read(range).ok()
    }

    /// Read bytes across adjacent regions.
    ///
    /// A read across regions, or across pieces of a region
    /// [in pieces](Region::in_pieces), returns an owned copy. Each other read
    /// borrows the bytes. The part in each `ReservedZeroReadable` region counts
    /// as a provisional read unless [`Self::with_reads_unlogged`] disables
    /// logging.
    ///
    /// # Errors
    ///
    /// - [`MemError::Unmapped`] with a [`FaultContext`] when a byte of the
    ///   range lies in no region.
    /// - [`MemError::ReservedStrictRead`] when a region the range reaches
    ///   is `ReservedStrict`. The error's `addr` is the first byte of the
    ///   range in that region.
    /// - [`MemError::OwnedByDevice`] when a device owns a byte of the
    ///   range.
    /// - [`MemError::Unsourced`] when a byte of the range is unsourced
    ///   ([`Self::mark_unsourced`]).
    pub fn read_checked(&self, range: ByteRange) -> Result<Cow<'_, [u8]>, MemError> {
        self.resolve_read(range)
    }

    /// Commit a host write to guest memory.
    ///
    /// An error leaves memory and the cached hash unchanged.
    /// This method treats register words as unmapped.
    /// [`StagingMemory::drain_into_observed`](crate::StagingMemory::drain_into_observed)
    /// applies register stores from a validated batch.
    ///
    /// # Errors
    ///
    /// - Each error of [`Self::validate_write`].
    /// - [`MemError::OwnedByDevice`] when a device owns a byte of the
    ///   write.
    /// - [`MemError::RegisterChangeUnsettled`] when a register file cannot
    ///   settle the DMA windows that the write changes
    ///   ([`Self::unsettled_by`]).
    pub fn apply_commit(&mut self, range: ByteRange, bytes: &[u8]) -> Result<(), MemError> {
        let span = self.write_span(range, bytes.len())?;
        if let Some(owned) = self.owned_error(range.start().raw(), range.length()) {
            return Err(owned);
        }
        let settled = match self.settle_change(&[range], &[]) {
            ChangeSettlement::Settled(settled) => settled,
            ChangeSettlement::Unsettled { real } => {
                return Err(MemError::RegisterChangeUnsettled {
                    real,
                    addr: range.start().raw(),
                });
            }
        };
        self.write_regions(range, bytes, span);
        self.install_settlement(settled);
        Ok(())
    }

    /// Write region bytes for a batch that [`Self::settle_batch`] accepted.
    ///
    /// An error leaves memory and the cached hash unchanged.
    /// The drain installs register words separately.
    ///
    /// # Errors
    ///
    /// As [`Self::validate_write`].
    pub(crate) fn apply_validated(
        &mut self,
        range: ByteRange,
        bytes: &[u8],
    ) -> Result<(), MemError> {
        let span = self.write_span(range, bytes.len())?;
        self.write_regions(range, bytes, span);
        Ok(())
    }

    /// Write `bytes` to the regions of `span`, which
    /// [`Self::write_span`] found for `range`. Then end the marks of the
    /// unsourced bytes in `range`, and renew the DMA windows that the write
    /// overlaps.
    fn write_regions(&mut self, range: ByteRange, bytes: &[u8], span: std::ops::Range<usize>) {
        let mut at = range.start().raw();
        let mut taken = 0usize;
        for idx in span {
            let region = &mut self.regions[idx];
            let offset = (at - region.base()) as usize;
            let n = (region.backing.len() - offset).min(bytes.len() - taken);
            let dirty = &mut region.dirty_pages;
            let stale = &mut self.page_hashes.get_mut()[idx].stale;
            let part = &bytes[taken..taken + n];
            region.backing.write(offset, part, |first_page, last_page| {
                dirty.mark_range(first_page, last_page);
                stale.mark_range(first_page, last_page);
            });
            at += n as u64;
            taken += n;
        }
        self.end_unsourced(range.start().raw(), range.length());
        self.renew_written_windows(range);
        self.cached_hash.set(None);
    }

    /// Validate a write against the region map and its access modes.
    ///
    /// The range may span adjacent regions.
    ///
    /// # Errors
    ///
    /// - [`MemError::LengthMismatch`] if `byte_len as u64 != range.length()`.
    /// - [`MemError::Unmapped`] if a byte of the range lies in no region.
    /// - [`MemError::ReservedWrite`] if a region the range reaches is not
    ///   `ReadWrite`. The error's `addr` is the first byte of the range in
    ///   that region.
    /// - [`MemError::ReservedWrite`] with the region [`READ_ONLY`] if a
    ///   read-only span of a protected memory holds a byte of the range.
    ///   The error's `addr` is the first such byte.
    pub fn validate_write(&self, range: ByteRange, byte_len: usize) -> Result<(), MemError> {
        self.write_span(range, byte_len).map(|_| ())
    }

    /// The indices of the `ReadWrite` regions a write of `byte_len` bytes
    /// over `range` lands in, refused as [`Self::validate_write`] refuses.
    fn write_span(
        &self,
        range: ByteRange,
        byte_len: usize,
    ) -> Result<std::ops::Range<usize>, MemError> {
        if byte_len as u64 != range.length() {
            return Err(MemError::LengthMismatch);
        }
        let start = range.start().raw();
        let span = self
            .region_span(start, range.length())
            .map_err(|_| MemError::Unmapped(self.fault_context(start)))?;
        if let Some(region) = self.regions[span.clone()]
            .iter()
            .find(|r| r.access() != RegionAccess::ReadWrite)
        {
            return Err(MemError::ReservedWrite {
                addr: start.max(region.base()),
                region: region.label(),
            });
        }
        if let Some(addr) = self.read_only_byte(start, range.length()) {
            return Err(MemError::ReservedWrite {
                addr,
                region: READ_ONLY,
            });
        }
        Ok(span)
    }

    /// Whether every byte of `[addr, addr + length)` lies in a region,
    /// whatever its access. The range may run across regions that sit end
    /// to end.
    pub fn holds(&self, addr: u64, length: u64) -> bool {
        self.region_span(addr, length).is_ok()
    }

    /// The indices of the regions that hold `[addr, addr + length)` end to
    /// end, or the first address of the range that no region holds.
    fn region_span(&self, addr: u64, length: u64) -> Result<std::ops::Range<usize>, u64> {
        if let Some(idx) = self.containing_region_index(addr, length) {
            return Ok(idx..idx + 1);
        }
        let end = addr.checked_add(length).ok_or(addr)?;
        let after = self.regions.partition_point(|r| r.base() <= addr);
        if length == 0 || after == 0 || addr < self.unmapped_below {
            return Err(addr);
        }
        let first = after - 1;
        let (mut idx, mut at) = (first, addr);
        // Regions are sorted and disjoint, so the region after one that
        // ends at `at` holds `at` only when it starts there.
        while at < end {
            match self.regions.get(idx) {
                Some(r) if r.base() <= at && at < r.end() => {
                    at = r.end();
                    idx += 1;
                }
                _ => return Err(at),
            }
        }
        Ok(first..idx)
    }

    /// Zero every dirty page across every region. A flat region keeps its
    /// storage, and a region [in pieces](Region::in_pieces) drops its pieces.
    ///
    /// # Panics
    ///
    /// As [`Region::reset_for_reuse`].
    pub fn reset_for_reuse(&mut self) {
        // Every page the reset zeroes goes stale, so its term drops out.
        for (r, h) in self.regions.iter_mut().zip(self.page_hashes.get_mut()) {
            for (stale, dirty) in h.stale.bits.iter_mut().zip(&r.dirty_pages.bits) {
                *stale |= dirty;
            }
            r.reset_for_reuse();
        }
        self.register_tick = RegisterTick(0);
        self.reset_registers();
        self.dma_windows.clear();
        self.dma_clock = 0;
        self.unsourced_spans.clear();
        self.cached_hash.set(None);
        self.provisional_read_count.set(0);
        self.provisional_reads.borrow_mut().clear();
        self.provisional_journal.borrow_mut().clear();
    }

    /// Force the next [`content_hash`](Self::content_hash) call to re-walk
    /// dirty pages instead of returning the cached digest.
    #[doc(hidden)]
    pub fn invalidate_content_hash(&self) {
        self.cached_hash.set(None);
    }

    #[doc(hidden)]
    pub fn is_content_hash_cached(&self) -> bool {
        self.cached_hash.get().is_some()
    }

    /// 64-bit digest of the byte content, the region map, the register
    /// words, the DMA windows and the places of the unsourced bytes.
    ///
    /// Each region contributes its base, its size and the sum of its
    /// page terms; an all-zero page adds nothing. Each register word
    /// contributes its address, value and known bits. Each record word of
    /// a file contributes its value and known bits. Each DMA window
    /// contributes its fields and its generation after the count of
    /// windows; a memory with no window adds nothing for them. Each run of
    /// unsourced bytes ([`Self::mark_unsourced`]) contributes its start and
    /// its end; a memory with none adds nothing for them.
    ///
    /// The call brings up to date only the pages written since the previous
    /// call, so the cost follows the number of those pages. The result is
    /// cached until the next write.
    pub fn content_hash(&self) -> u64 {
        if let Some(h) = self.cached_hash.get() {
            return h;
        }
        let mut page_hashes = self.page_hashes.borrow_mut();
        let mut hasher = crate::hash::Fnv1aHasher::new();
        for (region, hashes) in self.regions.iter().zip(page_hashes.iter_mut()) {
            hashes.refresh(region);
            hasher.write(&region.base.to_le_bytes());
            hasher.write(&region.size().to_le_bytes());
            hasher.write(&hashes.acc.to_le_bytes());
        }
        self.hash_registers(&mut hasher);
        self.hash_dma_windows(&mut hasher);
        self.hash_unsourced(&mut hasher);
        let h = hasher.finish();
        drop(page_hashes);
        debug_assert_eq!(
            h,
            self.content_hash_from_scratch(),
            "incremental memory hash out of date"
        );
        self.cached_hash.set(Some(h));
        h
    }

    /// [`Self::content_hash`] computed from every written page, without
    /// the per-page terms the incremental path keeps.
    pub fn content_hash_from_scratch(&self) -> u64 {
        let mut hasher = crate::hash::Fnv1aHasher::new();
        for region in &self.regions {
            let len = region.backing.len();
            let mut acc = 0u64;
            region.dirty_pages.for_each_set(|p| {
                let off = p << RESET_PAGE_BITS;
                let end = (off + RESET_PAGE_SIZE).min(len);
                let page = region.backing.slice(off..end);
                acc = acc.wrapping_add(page_term(region.base, p, &page));
            });
            hasher.write(&region.base.to_le_bytes());
            hasher.write(&(len as u64).to_le_bytes());
            hasher.write(&acc.to_le_bytes());
        }
        self.hash_registers(&mut hasher);
        self.hash_dma_windows(&mut hasher);
        self.hash_unsourced(&mut hasher);
        hasher.finish()
    }

    /// Region that entirely contains `[addr, addr+length)`.
    ///
    /// Returns `None` when:
    /// - no region contains the range;
    /// - `addr` is below the floor that [`Self::unmap_below`] sets.
    pub fn containing_region(&self, addr: u64, length: u64) -> Option<&Region> {
        self.containing_region_index(addr, length)
            .map(|idx| &self.regions[idx])
    }

    fn containing_region_index(&self, addr: u64, length: u64) -> Option<usize> {
        let idx = self.regions.partition_point(|r| r.base() <= addr);
        if idx == 0 || addr < self.unmapped_below {
            return None;
        }
        self.regions[idx - 1]
            .contains(addr, length)
            .then_some(idx - 1)
    }

    /// Build a [`FaultContext`] for a faulting access whose range
    /// starts at `addr`. `addr` itself may still be mapped when the
    /// range overruns its region's end; see
    /// [`FaultContext::nearest_below`].
    pub fn fault_context(&self, addr: u64) -> FaultContext {
        let idx = self.regions.partition_point(|r| r.base() <= addr);
        let below = if idx > 0 {
            Some(self.regions[idx - 1].label())
        } else {
            None
        };
        let above = if idx < self.regions.len() {
            Some(self.regions[idx].label())
        } else {
            None
        };
        FaultContext {
            addr,
            nearest_below: below,
            nearest_above: above,
        }
    }
}

#[path = "guest_backing.rs"]
mod backing;
use backing::Backing;

#[cfg(test)]
#[path = "tests/region_pieces_tests.rs"]
mod region_pieces_tests;

#[path = "guest_install.rs"]
mod install;

#[cfg(test)]
#[path = "tests/install_check_tests.rs"]
mod install_check_tests;

#[path = "guest_window.rs"]
mod window;

#[path = "guest_fetch.rs"]
mod fetch;
pub use fetch::{FetchCode, FetchRefusal};

#[path = "guest_read_only.rs"]
mod read_only;
pub use read_only::READ_ONLY;

#[cfg(test)]
#[path = "tests/read_only_tests.rs"]
mod read_only_tests;

#[path = "guest_mfc_unmapped.rs"]
mod mfc_unmapped;

#[cfg(test)]
#[path = "tests/mfc_unmapped_tests.rs"]
mod mfc_unmapped_tests;

#[path = "guest_unmodelled.rs"]
mod unmodelled;

#[cfg(test)]
#[path = "tests/unmodelled_tests.rs"]
mod unmodelled_tests;

#[path = "guest_sourced.rs"]
mod sourced;
use sourced::SourcedWord;

#[cfg(test)]
#[path = "tests/sourced_word_tests.rs"]
mod sourced_word_tests;

#[path = "guest_unsourced.rs"]
mod unsourced;
pub use unsourced::UnsourcedOrigin;
use unsourced::UnsourcedSpan;

#[cfg(test)]
#[path = "tests/unsourced_tests.rs"]
mod unsourced_tests;

#[path = "guest_dma.rs"]
mod dma;
pub use dma::{DmaView, DmaWindow, DmaWindowChange};

#[cfg(test)]
#[path = "tests/dma_window_tests.rs"]
mod dma_window_tests;

#[cfg(test)]
#[path = "tests/dma_generation_tests.rs"]
mod dma_generation_tests;

#[cfg(test)]
#[path = "tests/register_expiry_tests.rs"]
mod register_expiry_tests;

#[cfg(test)]
#[path = "tests/register_settle_tests.rs"]
mod register_settle_tests;

#[cfg(test)]
#[path = "tests/apply_commit_settle_tests.rs"]
mod apply_commit_settle_tests;

#[cfg(test)]
#[path = "tests/register_written_settle_tests.rs"]
mod register_written_settle_tests;

#[path = "guest_register.rs"]
mod register;
pub use register::{
    BatchDryRun, Line, OwnedBytes, RegisterChange, RegisterClock, RegisterExpiry, RegisterLine,
    RegisterOwned, RegisterPassBack, RegisterRule, RegisterStore, RegisterTick, RegisterTimer,
    RegisterWord,
};
pub(crate) use register::{ChangeSettlement, RegisterSettlement};
use register::{RegisterFile, RegisterReader, RegisterWriter};

#[cfg(test)]
#[path = "tests/register_tests.rs"]
mod register_tests;

#[cfg(test)]
#[path = "tests/register_gate_tests.rs"]
mod register_gate_tests;

#[cfg(test)]
#[path = "tests/register_writer_tests.rs"]
mod register_writer_tests;

#[cfg(test)]
#[path = "tests/register_overwriter_tests.rs"]
mod register_overwriter_tests;

#[cfg(test)]
#[path = "tests/register_commit_path_tests.rs"]
mod register_commit_path_tests;

#[cfg(test)]
#[path = "tests/register_store_refusal_tests.rs"]
mod register_store_refusal_tests;

#[cfg(test)]
#[path = "tests/declaration_refusal_tests.rs"]
mod declaration_refusal_tests;

#[cfg(test)]
#[path = "tests/declaration_overlap_tests.rs"]
mod declaration_overlap_tests;

#[cfg(test)]
#[path = "tests/fetch_tests.rs"]
mod fetch_tests;

#[cfg(test)]
#[path = "tests/fetch_region_tests.rs"]
mod fetch_region_tests;

#[cfg(test)]
#[path = "tests/guest_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/incremental_hash_tests.rs"]
mod incremental_hash_tests;

#[cfg(test)]
#[path = "tests/remove_region_tests.rs"]
mod remove_region_tests;

#[cfg(test)]
#[path = "tests/region_span_tests.rs"]
mod region_span_tests;

#[cfg(test)]
#[path = "tests/provisional_rewind_tests.rs"]
mod provisional_rewind_tests;

#[cfg(test)]
#[path = "tests/region_view_real_tests.rs"]
mod region_view_real_tests;

#[cfg(test)]
#[path = "tests/spanning_read_tests.rs"]
mod spanning_read_tests;

#[cfg(test)]
#[path = "tests/register_line_tests.rs"]
mod register_line_tests;

#[cfg(test)]
#[path = "tests/register_clock_tests.rs"]
mod register_clock_tests;

#[cfg(test)]
#[path = "tests/register_line_refusal_tests.rs"]
mod register_line_refusal_tests;

#[cfg(test)]
#[path = "tests/alias_timeline_tests.rs"]
mod alias_timeline_tests;

#[cfg(test)]
#[path = "tests/owned_bytes_tests.rs"]
mod owned_bytes_tests;

#[cfg(test)]
#[path = "tests/owned_release_tests.rs"]
mod owned_release_tests;

#[cfg(test)]
#[path = "tests/owned_overlap_tests.rs"]
mod owned_overlap_tests;

#[cfg(test)]
#[path = "tests/owned_overlap_count_tests.rs"]
mod owned_overlap_count_tests;

#[cfg(test)]
#[path = "tests/owned_claim_settle_tests.rs"]
mod owned_claim_settle_tests;

#[cfg(test)]
#[path = "tests/committed_overlap_end_tests.rs"]
mod committed_overlap_end_tests;

#[cfg(test)]
#[path = "tests/caching_inhibited_span_tests.rs"]
mod caching_inhibited_span_tests;

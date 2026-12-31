//! The unmapped floor and code spans that loaders use to restrict access.
//!
//! A memory starts with no floor or code restriction. Title boot sets both.
//! The content hash excludes these loader settings.
//!
//! Facts: `hw.ppu.access.null_load`, `hw.ppu.access.low_load`, `hw.ppu.fetch.null`, `hw.ppu.fetch.stack`, `hw.ppu.fetch.heap`.

use super::{GuestMemory, RegionAccess};

/// Why the memory refuses a fetch at an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchRefusal {
    /// The memory refuses every access at the address.
    Unmapped,
    /// A region maps the address, but a fetch cannot read it.
    NoExecute,
    /// A region maps the address, and its byte is unsourced; see
    /// [`GuestMemory::mark_unsourced`].
    Unsourced {
        /// The address of the byte.
        addr: u64,
    },
}

impl GuestMemory {
    /// Refuse every access below `floor`: loads, stores, the commit
    /// pipeline and fetches.
    ///
    /// The bytes below the floor stay in their region. Only
    /// [`Self::as_bytes`] and [`Self::regions`] still reach them, for a
    /// host-side reader.
    pub fn unmap_below(&mut self, floor: u64) {
        self.unmapped_below = floor;
    }

    /// Record `[base, base + len)` as code, which a restricted memory
    /// fetches from. A span that overlaps or touches a recorded one
    /// merges with it.
    pub fn declare_code(&mut self, base: u64, len: u64) {
        super::read_only::merge_span(&mut self.code_spans, base, len);
    }

    /// The recorded code spans, in address order, none touching another.
    pub fn code_spans(&self) -> &[(u64, u64)] {
        &self.code_spans
    }

    /// Fetch only from the recorded code spans from now on.
    pub fn restrict_fetch(&mut self) {
        self.fetch_restricted = true;
    }

    /// The span `[start, end)` of fetchable bytes that holds `pc`.
    ///
    /// # Errors
    ///
    /// The refusals of [`Self::fetch_code`].
    pub fn fetch_span(&self, pc: u64) -> Result<(u64, u64), FetchRefusal> {
        self.fetch_code(pc).map(|code| code.span)
    }

    /// The fetchable span that holds `pc`, with the stored bytes it lies in.
    ///
    /// An unrestricted memory fetches from all of the region above the
    /// floor. A restricted memory fetches from the code span that holds
    /// `pc`, clipped to the same bytes. The returned span holds no unsourced
    /// byte. In a region [in pieces](crate::Region::in_pieces), the span and the
    /// bytes are those of the piece that holds `pc`.
    ///
    /// # Errors
    ///
    /// - [`FetchRefusal::Unsourced`] when a fetch can read `pc` and its byte
    ///   is unsourced.
    /// - [`FetchRefusal::Unmapped`] when `pc` is below the floor, in no
    ///   region, or in a region that refuses reads.
    /// - [`FetchRefusal::NoExecute`] when a region maps `pc` but a fetch
    ///   cannot read it:
    ///   - the region is zero-readable;
    ///   - the region is a window onto another unit;
    ///   - the memory is restricted and no code span holds `pc`.
    ///
    /// Facts: `hw.ppu.fetch.raw_spu`.
    pub fn fetch_code(&self, pc: u64) -> Result<FetchCode<'_>, FetchRefusal> {
        let region = self
            .containing_region(pc, 1)
            .ok_or(FetchRefusal::Unmapped)?;
        match region.access() {
            RegionAccess::ReadWrite if region.window.is_none() => {}
            RegionAccess::ReservedStrict => return Err(FetchRefusal::Unmapped),
            _ => return Err(FetchRefusal::NoExecute),
        }
        let (offset, bytes) = region.backing.run_at((pc - region.base()) as usize);
        let base = region.base() + offset as u64;
        let end = base.saturating_add(bytes.len() as u64);
        let fetchable = (base.max(self.unmapped_below), end);
        let span = if self.fetch_restricted {
            let idx = self.code_spans.partition_point(|&(b, _)| b <= pc);
            let (start, end) = idx
                .checked_sub(1)
                .map(|i| self.code_spans[i])
                .filter(|&(_, e)| pc < e)
                .ok_or(FetchRefusal::NoExecute)?;
            (start.max(fetchable.0), end.min(fetchable.1))
        } else {
            fetchable
        };
        let span = self
            .sourced_around(span, pc)
            .ok_or(FetchRefusal::Unsourced { addr: pc })?;
        Ok(FetchCode { span, base, bytes })
    }
}

/// A fetchable span and the stored bytes it lies in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchCode<'a> {
    /// The fetchable bytes `[start, end)`.
    pub span: (u64, u64),
    /// The guest address of `bytes[0]`.
    pub base: u64,
    /// The bytes of the region, or of the piece of it, that holds the span.
    pub bytes: &'a [u8],
}

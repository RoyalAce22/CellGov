//! Hypercall 3, `invalidate_htab_entries`, over the page tables that
//! [`super::page_table`] keeps in guest storage.
//!
//! The answer clears doubleword 0 of each entry that lv1's worker clears,
//! with memory writes. The PPU keeps a translation for one batch only, so
//! the cleared entries reach it at its next batch, as the `tlbie` that
//! lv1 issues gives them.

use std::collections::BTreeMap;

use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{be::read_u64, ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ppu_mmu::{PTES_PER_PTEG, PTE_BYTES, PTE_H};
use cellgov_ps3_abi::lv1::call::INVALIDATE_HTAB_ENTRIES;
use cellgov_ps3_abi::lv1::page_table::{
    invalidate_large_size, invalidate_match, invalidate_offset_mask, invalidate_pages,
    invalidate_primary_group, other_group, InvalidatePages, INVALIDATE_HTAB_ADDRESS_R3,
    INVALIDATE_HTAB_HIGH_R3, INVALIDATE_HTAB_HIGH_RESERVED, INVALIDATE_HTAB_SHIFT_R3,
    INVALIDATE_HTAB_SIZE_R3, INVALIDATE_IGNORED,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::address_space::{AddressSpace, AddressSpaceState};
use super::page_table::{
    doubleword0_at, entry_address, lv1_answer, named_space, read_table, refuse, TableUnread,
};
use crate::answer::{HypercallAnswer, HypercallDisposition};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: INVALIDATE_HTAB_ENTRIES,
    name: "invalidate_htab_entries",
    cost: None,
    handler: |request, input| {
        invalidate_entries(
            request,
            input.firmware,
            input.groups.memory().spaces(),
            input.storage,
        )
    },
}];

/// The most pages that CellGov searches in one call: one 256 MB segment
/// of 4 KB pages.
///
/// lv1 searches each page of the range, so its time grows with the
/// range. CellGov bounds the work of one call and refuses a longer
/// range.
pub(crate) const INVALIDATE_PAGE_LIMIT: u64 = 1 << 16;

/// The search of one call: the address space, its table and the pages.
struct Search<'a> {
    space: &'a AddressSpace,
    /// The real address of the table, or `None` when it has no storage.
    table: Option<u64>,
    pages: InvalidatePages,
    shift: u32,
}

impl Search<'_> {
    /// Adds to `cleared` the range of doubleword 0 of each entry that the
    /// worker clears for the page at `address`, with the virtual address
    /// bits `high` above it.
    fn page(
        &self,
        storage: &GuestMemory,
        high: u64,
        address: u64,
        cleared: &mut BTreeMap<u64, ByteRange>,
    ) -> Result<(), TableUnread> {
        let exp = self.space.htab_size_exp;
        let large = matches!(self.pages, InvalidatePages::Large { .. });
        let primary = invalidate_primary_group(high, address, self.shift, exp);
        let wanted = invalidate_match(high, address, large);
        let groups = [
            (primary, wanted),
            (other_group(primary, exp), wanted | PTE_H),
        ];
        for (group, wanted) in groups {
            for slot in group..group + PTES_PER_PTEG as u64 {
                if self.clears(storage, slot, wanted)? {
                    cleared.insert(slot, self.doubleword0_range(slot)?);
                }
            }
        }
        Ok(())
    }

    /// The range of doubleword 0 of entry `slot`.
    fn doubleword0_range(&self, slot: u64) -> Result<ByteRange, TableUnread> {
        self.table
            .and_then(|table| ByteRange::new(GuestAddr::new(entry_address(table, slot)), 8))
            .ok_or(TableUnread::NoStorage)
    }

    /// Whether the worker clears entry `slot` when it searches for the
    /// doubleword 0 `wanted`.
    ///
    /// The worker reads doubleword 1 only for a large page entry whose
    /// doubleword 0 matches.
    fn clears(&self, storage: &GuestMemory, slot: u64, wanted: u64) -> Result<bool, TableUnread> {
        if doubleword0_at(storage, self.table, slot)? & !INVALIDATE_IGNORED != wanted {
            return Ok(false);
        }
        let InvalidatePages::Large { index } = self.pages else {
            return Ok(true);
        };
        let entry = read_table(storage, self.table, slot, PTE_BYTES as u64)?;
        Ok(invalidate_large_size(read_u64(&entry, 8), index))
    }
}

/// Hypercall 3: clears the entries of the pages of 2^r7 bytes in
/// [r5, r5 + r6), with the virtual address bits r4 above r5.
///
/// The answer gives r3 = 0 and clears r4 to r10. It writes 8 zero bytes
/// over doubleword 0 of each entry that lv1's worker clears; see
/// [`invalidate_primary_group`].
///
/// A call that fails one of lv1's checks gets lv1's own r3, with r4 to
/// r10 cleared. See [`INVALIDATE_HTAB_HIGH_R3`] for the checks and their
/// order. lv1 checks the address space first, and CellGov answers it
/// only as [`named_space`] allows.
///
/// The call is a refusal in these cases:
/// - [`named_space`] refuses it;
/// - the range holds more than [`INVALIDATE_PAGE_LIMIT`] pages;
/// - no storage holds an entry that the search reads;
/// - a device owns a byte of an entry that the search reads.
pub(crate) fn invalidate_entries(
    request: &HypercallRequest,
    firmware: Option<&str>,
    spaces: &AddressSpaceState,
    storage: &GuestMemory,
) -> HypercallDisposition {
    let space = match named_space(request, firmware, spaces) {
        Ok(space) => space,
        Err(missing) => return missing.disposition(request),
    };
    let (high, address, size, r7) = (request.r(4), request.r(5), request.r(6), request.r(7));
    if high & INVALIDATE_HTAB_HIGH_RESERVED != 0 {
        return lv1_answer(INVALIDATE_HTAB_HIGH_R3);
    }
    let mask = invalidate_offset_mask(r7);
    if size & mask != 0 {
        return lv1_answer(INVALIDATE_HTAB_SIZE_R3);
    }
    if address & mask != 0 {
        return lv1_answer(INVALIDATE_HTAB_ADDRESS_R3);
    }
    let Some(pages) = invalidate_pages(r7, space.page_size_count, space.page_shifts) else {
        return lv1_answer(INVALIDATE_HTAB_SHIFT_R3);
    };
    // invalidate_pages accepts only 12 or a byte of the page shifts.
    let shift = r7 as u32;
    let count = size >> shift;
    if count > INVALIDATE_PAGE_LIMIT {
        return refuse(
            request,
            "a page table invalidation of more pages than CellGov searches in one call",
        );
    }
    let search = Search {
        space,
        table: spaces.table_real(space.vas_id),
        pages,
        shift,
    };
    let mut cleared = BTreeMap::new();
    let (mut high, mut address) = (high, address);
    for _ in 0..count {
        if let Err(unread) = search.page(storage, high, address, &mut cleared) {
            return unread.refusal(
                request,
                "a page table invalidation's search",
                "a page table invalidation with no storage for the table",
            );
        }
        address = address.wrapping_add(1 << shift);
        if address == 0 {
            high = high.wrapping_add(1);
        }
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    for range in cleared.into_values() {
        answer.effects.push(Effect::SharedWriteIntent {
            range,
            bytes: WritePayload::new(vec![0; 8]),
            source: request.unit,
            source_time: request.tick,
        });
    }
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/invalidate_tests.rs"]
mod tests;

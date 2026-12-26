//! The page table entries that lv1 invalidates when it tears down a
//! memory region.

use std::ops::Range;

use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{be::read_u64, ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_BYTES, PTE_RPN, PTE_V};
use cellgov_ps3_abi::lv1::address_space::htab_size;
use cellgov_ps3_abi::lv1::page_table::valid;

use super::address_space::AddressSpaceState;
use super::page_table::{entry_address, read_table, TableUnread};
use crate::request::HypercallRequest;

/// The writes that clear V in each valid page table entry that maps a
/// real address in one of `reals`.
///
/// Each write covers doubleword 0 and keeps its other bits. Doubleword 1
/// stays as the table holds it. lv1 finds the entries by the region id
/// that it keeps for each one. CellGov finds them by the real address in
/// doubleword 1, so each range of `reals` must belong to the torn down
/// region alone.
///
/// The function reads every entry of each table in `spaces`. A table
/// with no storage holds no entry.
///
/// Facts: `topic:lv1.spe.region_unmap`.
///
/// # Errors
///
/// Returns the [`TableUnread`] of the first table with a byte that a
/// device owns.
pub(crate) fn unmap_reals(
    request: &HypercallRequest,
    storage: &GuestMemory,
    spaces: &AddressSpaceState,
    reals: &[Range<u64>],
) -> Result<Vec<Effect>, TableUnread> {
    let mut writes = Vec::new();
    for space in spaces.spaces() {
        let Some(table) = spaces.table_real(space.vas_id) else {
            continue;
        };
        let bytes = match read_table(storage, Some(table), 0, htab_size(space.htab_size_exp)) {
            Ok(bytes) => bytes,
            Err(TableUnread::NoStorage) => continue,
            Err(owned) => return Err(owned),
        };
        for (index, entry) in (0..).zip(bytes.as_chunks::<PTE_BYTES>().0) {
            let doubleword0 = read_u64(entry, 0);
            let real = read_u64(entry, 8) & PTE_RPN;
            if !valid(doubleword0) || !reals.iter().any(|range| range.contains(&real)) {
                continue;
            }
            let bytes = (doubleword0 & !PTE_V).to_be_bytes().to_vec();
            let at = GuestAddr::new(entry_address(table, index));
            let range = ByteRange::new(at, bytes.len() as u64).ok_or(TableUnread::NoStorage)?;
            writes.push(Effect::SharedWriteIntent {
                range,
                bytes: WritePayload::new(bytes),
                source: request.unit,
                source_time: request.tick,
            });
        }
    }
    Ok(writes)
}

#[cfg(test)]
#[path = "tests/region_unmap_tests.rs"]
mod tests;

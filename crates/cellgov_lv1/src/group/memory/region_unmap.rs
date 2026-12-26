//! The page table entries that map the memory of a region that lv1
//! releases.

use std::ops::Range;

use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{be::read_u64, ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_BYTES, PTE_RPN, PTE_V};
use cellgov_ps3_abi::lv1::address_space::htab_size;
use cellgov_ps3_abi::lv1::page_table::valid;

use super::address_space::AddressSpaceState;
use super::page_table::{entry_address, read_table, TableUnread};
use crate::request::HypercallRequest;

/// The real address and doubleword 0 of each valid page table entry that
/// maps a real address in one of `reals`.
///
/// The function reads every entry of each table in `spaces`. A table
/// with no storage holds no entry.
///
/// # Errors
///
/// Returns the [`TableUnread`] of the first table with a byte that a
/// device owns.
fn entries_that_map(
    storage: &GuestMemory,
    spaces: &AddressSpaceState,
    reals: &[Range<u64>],
) -> Result<Vec<(u64, u64)>, TableUnread> {
    let mut entries = Vec::new();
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
            if valid(doubleword0) && reals.iter().any(|range| range.contains(&real)) {
                entries.push((entry_address(table, index), doubleword0));
            }
        }
    }
    Ok(entries)
}

/// Whether a valid page table entry of a table in `spaces` maps a real
/// address in `reals`.
///
/// # Errors
///
/// Returns the error of [`entries_that_map`].
pub(crate) fn maps_reals(
    storage: &GuestMemory,
    spaces: &AddressSpaceState,
    reals: Range<u64>,
) -> Result<bool, TableUnread> {
    let entries = entries_that_map(storage, spaces, &[reals])?;
    Ok(!entries.is_empty())
}

/// The writes that clear V in each valid page table entry that maps a
/// real address in one of `reals`.
///
/// Each write covers doubleword 0 and keeps its other bits. Doubleword 1
/// stays as the table holds it.
///
/// Each range of `reals` must belong to a destroyed region alone. The
/// function finds each entry by the real address in its doubleword 1.
///
/// Facts: `topic:lv1.spe.region_unmap`.
///
/// # Errors
///
/// Returns the error of [`entries_that_map`].
pub(crate) fn unmap_reals(
    request: &HypercallRequest,
    storage: &GuestMemory,
    spaces: &AddressSpaceState,
    reals: &[Range<u64>],
) -> Result<Vec<Effect>, TableUnread> {
    let mut writes = Vec::new();
    for (address, doubleword0) in entries_that_map(storage, spaces, reals)? {
        let bytes = (doubleword0 & !PTE_V).to_be_bytes().to_vec();
        let range = ByteRange::new(GuestAddr::new(address), bytes.len() as u64)
            .ok_or(TableUnread::NoStorage)?;
        writes.push(Effect::SharedWriteIntent {
            range,
            bytes: WritePayload::new(bytes),
            source: request.unit,
            source_time: request.tick,
        });
    }
    Ok(writes)
}

#[cfg(test)]
#[path = "tests/region_unmap_tests.rs"]
mod tests;

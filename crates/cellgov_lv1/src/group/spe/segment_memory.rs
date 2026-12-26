//! The memory accesses of a type 1 SPE at effective addresses.
//!
//! The SPE translates through the SLB entries of hypercall 62 and the page
//! table of the address space that its construct named. An access that the
//! console answers with an interrupt of the SPE's memory flow controller is
//! a refusal here.

use std::collections::BTreeMap;

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::page_table::{select_hid6_lb, select_sdr1};
use cellgov_ps3_abi::lv1::spe::slb::SPE_SLB_ENTRIES;
use cellgov_ps3_abi::lv1::spe::LOGICAL_SPE_AREA_SIZE;

use super::segment_service::{SpeTables, SpeTranslator};
use super::shadow::physical_area;
use crate::answer::UnmodelledError;
use crate::group::state::GroupStates;

const NO_TABLE: UnmodelledError = UnmodelledError::new(
    "a program segment request on an SPE for whose address space the hypervisor holds no page table",
);

const PAGE_SIZES: UnmodelledError = UnmodelledError::new(
    "a program segment request on an SPE whose address space does not name two large page sizes",
);

const WRAPS: UnmodelledError =
    UnmodelledError::new("an SPE access that passes the end of the address space");

const NO_VALUE: UnmodelledError = UnmodelledError::new(
    "an SPE read of a byte that no storage holds or that a device owns, in a program segment request",
);

const NO_STORAGE: UnmodelledError = UnmodelledError::new(
    "an SPE write to a byte that CellGov holds no writable storage for, in a program segment request",
);

const SPU_AREA: UnmodelledError = UnmodelledError::new(
    "an SPE access to the area of a physical SPU that another SPE holds, in a program segment request",
);

/// The area of the physical SPU of each enabled SPE. The memory holds only
/// a copy of the bytes there: the SPU keeps its own local store and
/// registers.
pub(super) fn spu_areas(groups: &GroupStates, firmware: Option<&str>) -> Vec<ByteRange> {
    let enabled = groups.spe().enabled().enabled().values();
    enabled
        .filter_map(|enabled| {
            let at = GuestAddr::new(physical_area(firmware?, enabled)?);
            ByteRange::new(at, LOGICAL_SPE_AREA_SIZE)
        })
        .collect()
}

/// The registers that translate the addresses of the SPE `spe`.
///
/// When lv1 starts the request, it loads the page table and the first two
/// page shifts of the construct's address space into the registers of the
/// SPE. The page sizes have the encoding of HID6\[LB\]
/// [CBE-Handbook p:111 s:4.3.5.3].
///
/// Facts: `topic:lv1.spe.translation_of_a_type_1_spe`.
///
/// # Errors
///
/// Returns the reason why the hypervisor does not hold them.
pub(super) fn tables(groups: &GroupStates, spe: u64) -> Result<SpeTables, UnmodelledError> {
    let vas_id = groups.spe().spes().spe(spe).ok_or(NO_TABLE)?.vas_id;
    let spaces = groups.memory().spaces();
    let space = spaces.spaces().iter().find(|space| space.vas_id == vas_id);
    let (space, table) = space.zip(spaces.table_real(vas_id)).ok_or(NO_TABLE)?;
    if space.page_size_count < 2 {
        return Err(PAGE_SIZES);
    }
    let mut slb = [(0, 0); SPE_SLB_ENTRIES as usize];
    for (index, slot) in (0u64..).zip(&mut slb) {
        if let Some(entry) = groups.spe().slb().entries().get(&(spe, index)) {
            *slot = (entry.esid, entry.vsid);
        }
    }
    Ok(SpeTables {
        slb,
        sdr: select_sdr1(table, space.htab_size_exp),
        page_sizes: select_hid6_lb(space.page_size_count, space.page_shifts),
    })
}

/// The accesses of one step of an SPE.
pub(super) struct SpeMemory<'a> {
    pub(super) memory: &'a GuestMemory,
    pub(super) tables: SpeTables,
    pub(super) translate: SpeTranslator,
    /// The areas of the physical SPUs, which no access can reach here.
    pub(super) spu_areas: Vec<ByteRange>,
    /// The page table entry bytes that the accesses change, by real address.
    pub(super) entry_writes: BTreeMap<u64, u8>,
}

impl SpeMemory<'_> {
    /// The real range of each page that `len` bytes from the effective
    /// address `ea` reach, in order.
    fn ranges(
        &mut self,
        ea: u64,
        len: u64,
        write: bool,
    ) -> Result<Vec<ByteRange>, UnmodelledError> {
        let mut ranges = Vec::new();
        let mut at = ea;
        let mut left = len;
        while left != 0 {
            let page = (self.translate)(&self.tables, self.memory, at, write)
                .map_err(|error| UnmodelledError::new(error.what))?;
            let offset = at.wrapping_sub(page.ea);
            let part = page
                .len
                .checked_sub(offset)
                .filter(|&part| part != 0)
                .ok_or(WRAPS)?
                .min(left);
            let real = page.ra.checked_add(offset).ok_or(WRAPS)?;
            let range = ByteRange::new(GuestAddr::new(real), part).ok_or(WRAPS)?;
            if self.spu_areas.iter().any(|area| area.overlaps(range)) {
                return Err(SPU_AREA);
            }
            ranges.push(range);
            self.entry_writes.extend(page.entry_writes);
            left -= part;
            if left != 0 {
                at = at.checked_add(part).ok_or(WRAPS)?;
            }
        }
        Ok(ranges)
    }

    /// The `len` bytes at the effective address `ea`.
    ///
    /// # Errors
    ///
    /// Returns the reason when an address does not translate or lies in the
    /// area of a physical SPU, or when the memory gives no value for a byte.
    pub(super) fn read(&mut self, ea: u64, len: u64) -> Result<Vec<u8>, UnmodelledError> {
        let mut bytes = Vec::new();
        for range in self.ranges(ea, len, false)? {
            bytes.extend_from_slice(&self.memory.read(range).ok_or(NO_VALUE)?);
        }
        Ok(bytes)
    }

    /// The `N` bytes at the effective address `ea`, as [`Self::read`] reads
    /// them.
    pub(super) fn array<const N: usize>(&mut self, ea: u64) -> Result<[u8; N], UnmodelledError> {
        let bytes = self.read(ea, N as u64)?;
        <[u8; N]>::try_from(bytes).map_err(|_| NO_VALUE)
    }

    /// The writes that put `bytes` at the effective address `ea`.
    ///
    /// # Errors
    ///
    /// Returns the reason when an address does not translate or lies in the
    /// area of a physical SPU, or when no writable storage holds a byte.
    pub(super) fn write(
        &mut self,
        ea: u64,
        bytes: &[u8],
    ) -> Result<Vec<(ByteRange, Vec<u8>)>, UnmodelledError> {
        let mut writes = Vec::new();
        let mut rest = bytes;
        for range in self.ranges(ea, bytes.len() as u64, true)? {
            // Each range is a part of `bytes`, so its length fits.
            let (part, after) = rest.split_at(range.length() as usize);
            self.memory
                .validate_write(range, part.len())
                .map_err(|_| NO_STORAGE)?;
            writes.push((range, part.to_vec()));
            rest = after;
        }
        Ok(writes)
    }
}

#[cfg(test)]
#[path = "tests/segment_memory_tests.rs"]
mod tests;

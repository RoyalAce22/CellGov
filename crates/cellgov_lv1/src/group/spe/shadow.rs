//! The storage that holds the shadow pages of the logical SPEs, and the
//! answer of `write_htab_entry` for a page in a logical SPE's regions.
//!
//! lv1 backs each shadow page with a zero-filled page of its own memory,
//! at a real address that no call gives the partition; see
//! [`cellgov_ps3_abi::lv1::spe`]. CellGov keeps the pages in guest
//! storage at [`SHADOW_STORAGE_BASE`], so that the PPU reads them
//! through the page table. Each SPE gets the next page of the storage,
//! and a destroyed SPE keeps its page. So each page that an SPE gets
//! holds 0, as lv1's page does after the construct.

use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu_privilege_1::{spu_privilege_1_area, INT_STAT_OFFSETS};
use cellgov_ps3_abi::lv1::page_table::{read_only, STORED_MEMORY_LIMIT};
use cellgov_ps3_abi::lv1::spe::area::{
    boot_spes, LOGICAL_SPE_AREA_PAGE_SHIFT_MAX, WRITE_HTAB_IDLE_SPE_AREA_R3,
    WRITE_HTAB_SPE_AREA_PAGE_SIZE_R3,
};
use cellgov_ps3_abi::lv1::spe::authenticate::SPE_START_ZEROED_COPY_OFFSETS;
use cellgov_ps3_abi::lv1::spe::fault_copy::FAULT_COPIES;
use cellgov_ps3_abi::lv1::spe::{
    LOGICAL_SPE_AREA_SIZE, LOGICAL_SPE_STATUS_OFFSET, WRITE_HTAB_SHADOW_PAGE_SIZE_R3,
    WRITE_HTAB_SHADOW_WRITABLE_R3,
};

use super::construct::{LogicalSpe, SHADOW_PAGE_SHIFT};
use super::{EnabledSpe, SpeState};
use crate::answer::{HypercallAnswer, UnmodelledError, UnsourcedWrite};
use crate::group::memory::page_table::{PAGE_TABLE_STORAGE_BASE, PAGE_TABLE_STORAGE_BYTES};
use crate::request::HypercallRequest;

/// The real address of the storage that holds the shadow pages.
///
/// CellGov chooses the address, with these properties:
/// - It lies above the hypervisor's page table storage.
/// - Each page is at or below [`STORED_MEMORY_LIMIT`], so an entry that
///   maps a shadow page stores the WIMG of memory, M.
///
/// The compiler checks both properties.
pub const SHADOW_STORAGE_BASE: u64 = 0x1100_0000;

/// The number of shadow pages that the storage holds. CellGov chooses the
/// number; a construct past it is a refusal.
pub const SHADOW_STORAGE_PAGES: u64 = 16;

const _: () = assert!(PAGE_TABLE_STORAGE_BASE + PAGE_TABLE_STORAGE_BYTES <= SHADOW_STORAGE_BASE);
const _: () = assert!(
    SHADOW_STORAGE_BASE + (SHADOW_STORAGE_PAGES << SHADOW_PAGE_SHIFT) - 1 <= STORED_MEMORY_LIMIT
);

/// The region that holds the shadow pages, for a boot that runs the
/// kernel under CellGov's hypervisor.
pub fn shadow_storage() -> Region {
    Region::new(
        SHADOW_STORAGE_BASE,
        (SHADOW_STORAGE_PAGES << SHADOW_PAGE_SHIFT) as usize,
        "lv1 shadow pages",
        PageSize::Page4K,
    )
}

/// The real address of shadow page `index` of the storage, or `None`
/// when the storage holds no such page.
pub(crate) fn shadow_page_real(index: u64) -> Option<u64> {
    (index < SHADOW_STORAGE_PAGES).then(|| SHADOW_STORAGE_BASE + (index << SHADOW_PAGE_SHIFT))
}

/// The answer of `write_htab_entry` for a valid entry whose page lies in
/// a region of a logical SPE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpeRegionPage {
    /// The page lies in a shadow page, at this real address.
    Shadow(u64),
    /// The page lies in the area of a physical SPU, at this real address.
    /// No CellGov storage holds the page.
    Area(u64),
    /// The page lies in a region of a destroyed SPE, which lv1's region
    /// lookup does not find.
    Dead,
    /// lv1's translation refuses the entry with this r3.
    Lv1(u64),
    /// CellGov refuses the entry for this reason.
    Refused(&'static str),
}

/// The answer for a valid entry whose page of 2^`shift` bytes lies at
/// the logical partition address `address`.
///
/// The answer is `None` when no region of an SPE in `group`, held or
/// destroyed, holds the address. A page in a destroyed SPE's region gets
/// [`SpeRegionPage::Dead`] for each size and each read only flag. lv1
/// finds the region by the page's address alone, and its translation
/// checks the page's size; see [`cellgov_ps3_abi::lv1::spe`]. `firmware`
/// selects the areas of the physical SPUs.
pub(crate) fn region_page(
    firmware: &str,
    group: &SpeState,
    address: u64,
    shift: u32,
    doubleword1: u64,
) -> Option<SpeRegionPage> {
    let spes = group.spes();
    let inside = |base: u64, size: u64| address >= base && address - base < size;
    let shadow_size = 1u64 << SHADOW_PAGE_SHIFT;
    // Teardown marks both regions of a type 0 or type 1 SPE as dead.
    // lv1 returns the dead-region status for a lookup of either address.
    // Facts: `topic:lv1.spe.type_0_teardown`,
    // `topic:lv1.spe.type_1_teardown_s_regions`.
    if spes
        .destroyed()
        .values()
        .any(|spe| inside(spe.area, LOGICAL_SPE_AREA_SIZE) || inside(spe.shadow, shadow_size))
    {
        return Some(SpeRegionPage::Dead);
    }
    for spe in spes.spes().values() {
        if inside(spe.area, LOGICAL_SPE_AREA_SIZE) {
            if group.enabled().requests().runs(spe.id) {
                return Some(SpeRegionPage::Refused(
                    "a valid entry whose page lies in the area of an SPE that runs a request, \
                     whose physical SPU CellGov does not hold",
                ));
            }
            let enabled = group.enabled().enabled().get(&spe.id);
            return Some(area_page(firmware, enabled, address - spe.area, shift));
        }
        if !inside(spe.shadow, shadow_size) {
            continue;
        }
        return Some(if shift > SHADOW_PAGE_SHIFT {
            SpeRegionPage::Lv1(WRITE_HTAB_SHADOW_PAGE_SIZE_R3)
        } else if !read_only(doubleword1) {
            SpeRegionPage::Lv1(WRITE_HTAB_SHADOW_WRITABLE_R3)
        } else {
            SpeRegionPage::Shadow(spe.shadow_real + (address - spe.shadow))
        });
    }
    None
}

/// The answer for a page of 2^`shift` bytes at `offset` in the area of a
/// held SPE.
///
/// `enabled` gives the SPE's physical SPU, and is `None` for an SPE that
/// holds none. The caller gives no SPE that runs a request, whose physical
/// SPU CellGov does not hold.
///
/// Facts: `topic:lv1.spe.translation_of_an_spe_area`.
fn area_page(
    firmware: &str,
    enabled: Option<&EnabledSpe>,
    offset: u64,
    shift: u32,
) -> SpeRegionPage {
    let Some(enabled) = enabled else {
        return SpeRegionPage::Lv1(WRITE_HTAB_IDLE_SPE_AREA_R3);
    };
    if shift > LOGICAL_SPE_AREA_PAGE_SHIFT_MAX {
        return SpeRegionPage::Lv1(WRITE_HTAB_SPE_AREA_PAGE_SIZE_R3);
    }
    match physical_area(firmware, enabled) {
        Some(area) => SpeRegionPage::Area(area + offset),
        None => SpeRegionPage::Refused(
            "a valid entry whose page lies in the area of a physical SPU \
             whose real address no source gives",
        ),
    }
}

/// The real address of the area of the physical SPU that `enabled` holds,
/// or `None` when no source gives it at `firmware`.
pub(super) fn physical_area(firmware: &str, enabled: &EnabledSpe) -> Option<u64> {
    boot_spes(firmware)?.area(enabled.spu)
}

/// The real address of the interrupt status register of `class` of the
/// physical SPU that `enabled` holds.
///
/// The address is `None` for a class above 2, and when no source gives it
/// at `firmware`.
pub(super) fn physical_interrupt_status(
    firmware: &str,
    enabled: &EnabledSpe,
    class: usize,
) -> Option<u64> {
    let offset = INT_STAT_OFFSETS.get(class)?;
    Some(physical_privilege_1(firmware, enabled)? + offset)
}

/// The real address of the privilege 1 area of the physical SPU that
/// `enabled` holds, or `None` when no source gives it at `firmware`.
pub(super) fn physical_privilege_1(firmware: &str, enabled: &EnabledSpe) -> Option<u64> {
    let spes = boot_spes(firmware)?;
    let chip_spe = spes.chip_spe(enabled.spu)?;
    Some(spu_privilege_1_area(spes.mmio_base, chip_spe))
}

/// The register of `len` bytes at the real address `at`, or `None` when
/// `storage` does not hold it.
pub(super) fn read_register(storage: &GuestMemory, at: u64, len: u64) -> Option<u64> {
    let bytes = storage.read(ByteRange::new(GuestAddr::new(at), len)?)?;
    Some(
        bytes
            .iter()
            .fold(0, |word, &byte| word << 8 | u64::from(byte)),
    )
}

/// The word of the fault register at the real address `at` after the stores
/// of `effects`, which lv1 made earlier in the same call. `None` when
/// neither the stores nor `storage` give it.
///
/// A store to a fault register replaces its word. An interrupt status
/// register is different, because a store clears bits of it.
///
/// # Panics
///
/// Panics in a debug build when a store of `effects` reaches a part of the
/// register, because lv1 stores each fault register whole.
pub(super) fn fault_register(storage: &GuestMemory, effects: &[Effect], at: u64) -> Option<u64> {
    let register = ByteRange::new(GuestAddr::new(at), 8)?;
    let stored = effects.iter().rev().find_map(|effect| match effect {
        Effect::SharedWriteIntent { range, bytes, .. } if range.overlaps(register) => {
            debug_assert_eq!(*range, register, "a store to a part of a fault register");
            <[u8; 8]>::try_from(bytes.bytes()).ok()
        }
        _ => None,
    });
    stored
        .map(u64::from_be_bytes)
        .or_else(|| read_register(storage, at, 8))
}

/// The refusal of an interrupt status copy when CellGov holds no storage for
/// the shadow page.
pub(super) const NO_SHADOW_PAGE: UnmodelledError = UnmodelledError::new(
    "an SPE interrupt status copy to a shadow page that CellGov holds no storage for",
);

/// Adds to `answer` lv1's writes of `status`, the interrupt status of `class`
/// of a physical SPU, to the shadow page of the type 0 SPE `spe`. Before that
/// write come the writes of the fault registers that [`FAULT_COPIES`] gives
/// for `class` and `status`. `enabled` gives the SPU of the SPE.
///
/// The copy of a fault register holds the word that the earlier stores of
/// `answer` leave in the register. `storage` holds no word of a fault
/// register whose value no source gives. The copy of such a register goes to
/// [`HypercallAnswer::unsourced`].
///
/// # Errors
///
/// Returns the refusal text when `storage` does not hold the shadow page.
///
/// Facts: `lv1.spe.get_spe_interrupt_status_type_0_shadow_copy`.
pub(super) fn status_copy(
    request: &HypercallRequest,
    storage: &GuestMemory,
    firmware: &str,
    (spe, enabled): (&LogicalSpe, &EnabledSpe),
    (class, status): (usize, u64),
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    let registers = physical_privilege_1(firmware, enabled);
    for copy in FAULT_COPIES.iter().filter(|c| c.made_for(class, status)) {
        let at = spe.shadow_real + copy.offset;
        let word =
            registers.and_then(|r| fault_register(storage, &answer.effects, r + copy.offset));
        if let Some(word) = word {
            let write = doubleword_write(request, storage, at, word).ok_or(NO_SHADOW_PAGE)?;
            answer.effects.push(write);
            continue;
        }
        let range = ByteRange::new(GuestAddr::new(at), 8)
            .filter(|range| storage.holds(range.start().raw(), range.length()))
            .ok_or(NO_SHADOW_PAGE)?;
        answer.unsourced.push(UnsourcedWrite {
            range,
            what: copy.what,
        });
    }
    let write = INT_STAT_OFFSETS
        .get(class)
        .and_then(|offset| doubleword_write(request, storage, spe.shadow_real + offset, status))
        .ok_or(NO_SHADOW_PAGE)?;
    answer.effects.push(write);
    Ok(())
}

/// Adds to `answer` lv1's write of `status` to the execution status
/// doubleword of the shadow page of `spe`.
///
/// # Errors
///
/// Returns the refusal text when `storage` does not hold the doubleword.
pub(super) fn write_status(
    request: &HypercallRequest,
    storage: &GuestMemory,
    spe: &LogicalSpe,
    status: u64,
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    let at = spe.shadow_real + LOGICAL_SPE_STATUS_OFFSET;
    let write = doubleword_write(request, storage, at, status).ok_or(UnmodelledError::new(
        "an SPE whose shadow page's status doubleword CellGov holds no storage for",
    ))?;
    answer.effects.push(write);
    Ok(())
}

/// Adds to `answer` lv1's write of 0 to each doubleword of
/// [`SPE_START_ZEROED_COPY_OFFSETS`] of the shadow page of `spe`, in the
/// order of that list.
///
/// # Errors
///
/// Returns the refusal text when `storage` does not hold one of the
/// doublewords.
pub(super) fn zero_copies(
    request: &HypercallRequest,
    storage: &GuestMemory,
    spe: &LogicalSpe,
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    for offset in SPE_START_ZEROED_COPY_OFFSETS {
        let zero = doubleword_write(request, storage, spe.shadow_real + offset, 0);
        answer.effects.push(zero.ok_or(UnmodelledError::new(
            "an SPE whose shadow page's register copies CellGov holds no storage for",
        ))?);
    }
    Ok(())
}

/// lv1's write of `word` to the doubleword at the real address `at`, or
/// `None` when `storage` does not hold the doubleword.
pub(super) fn doubleword_write(
    request: &HypercallRequest,
    storage: &GuestMemory,
    at: u64,
    word: u64,
) -> Option<Effect> {
    bytes_write(request, storage, at, word.to_be_bytes().to_vec())
}

/// lv1's write of `bytes` from the real address `at`, or `None` when
/// `storage` does not hold each byte.
pub(super) fn bytes_write(
    request: &HypercallRequest,
    storage: &GuestMemory,
    at: u64,
    bytes: Vec<u8>,
) -> Option<Effect> {
    let range = ByteRange::new(GuestAddr::new(at), bytes.len() as u64)
        .filter(|range| storage.holds(range.start().raw(), range.length()))?;
    Some(Effect::SharedWriteIntent {
        range,
        bytes: WritePayload::new(bytes),
        source: request.unit,
        source_time: request.tick,
    })
}

#[cfg(test)]
#[path = "tests/shadow_tests.rs"]
mod tests;

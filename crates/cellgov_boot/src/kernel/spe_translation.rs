//! Gives the hypervisor the PPU model's page table search for the memory
//! accesses of a type 1 SPE.
//!
//! The hypervisor does not depend on the PPU model, so the kernel run joins
//! the two.

use cellgov_lv1::{SpePage, SpePageError, SpeTables};
use cellgov_mem::GuestMemory;
use cellgov_ppu::mmu::translate_spe_address;

/// The page that translates `ea` for an access of an SPE with `tables`. The
/// function is a [`cellgov_lv1::SpeTranslator`].
///
/// # Errors
///
/// Returns the reason of [`translate_spe_address`].
pub(super) fn translate(
    tables: &SpeTables,
    memory: &GuestMemory,
    ea: u64,
    write: bool,
) -> Result<SpePage, SpePageError> {
    let (slb, sizes) = (&tables.slb, tables.page_sizes);
    let found = translate_spe_address(slb, tables.sdr, sizes, memory, ea, write);
    let (page, entry_writes) = found.map_err(|error| SpePageError { what: error.what })?;
    Ok(SpePage {
        ea: page.ea,
        ra: page.ra,
        len: page.len,
        entry_writes,
    })
}

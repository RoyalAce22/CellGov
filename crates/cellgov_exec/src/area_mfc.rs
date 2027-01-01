//! What an SPU behind the area of a physical SPU asks the runtime when it
//! issues its own MFC command, and why CellGov does not run a command.

use cellgov_diag::{Gap, System};
use cellgov_dma::{DmaRequest, MfcCommandError};
use cellgov_mem::ByteRange;
use cellgov_sync::RESERVATION_LINE_BYTES;

use crate::mfc_translation::{MfcAccess, MfcTranslationError};

/// The MFC of the area of a physical SPU, as a step of its SPU sees it.
pub trait AreaMfc: core::fmt::Debug {
    /// Whether `MFC_CNTL` leaves the command queues in normal operation.
    ///
    /// [CBEA p:227 s:15.10] A suspended queue takes commands and runs none, and a queue in the purge state takes none.
    fn queues_run(&self) -> bool;

    /// The main storage that a command reaches with `access` at the `len`
    /// bytes from the effective address `ea`. The result has one entry for
    /// each page that the bytes reach, in the order of their addresses.
    ///
    /// # Errors
    ///
    /// Returns why CellGov does not run the command, for the first page that
    /// gives a reason.
    fn main_storage_pages(
        &self,
        ea: u64,
        len: u64,
        access: MfcAccess,
    ) -> Result<Vec<AreaMainStorage>, MfcRefusal>;

    /// Checks that a queued get of the MFC writes the local-store byte at
    /// `lsa` before the command `put` reads it.
    ///
    /// # Errors
    ///
    /// Returns [`MfcRefusal::UnwrittenLocalStore`] when no queued get writes
    /// the byte, and [`MfcRefusal::Unmodelled`] when `put` can read it first.
    fn queued_byte(&self, put: &DmaRequest, lsa: u32) -> Result<(), MfcRefusal>;
}

/// The main storage of one MFC command in one page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaMainStorage {
    /// The real addresses.
    pub range: ByteRange,
    /// Whether the page is caching-inhibited storage.
    pub caching_inhibited: bool,
    /// The bytes of the page table entry that the access changes, as in
    /// [`crate::MfcPage::entry_writes`].
    pub entry_writes: Vec<(ByteRange, u8)>,
}

/// An MFC command of an SPU behind an area that CellGov does not run. The
/// SPU stops before the command has an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the MFC command word 0x{word:08x} at the effective address 0x{ea:016x}: {refusal}")]
pub struct RefusedMfcCommand {
    /// The word that the program wrote to `MFC_Cmd`, with the class ids.
    pub word: u32,
    /// The effective address of the command, or of the element for a list.
    /// When CellGov refuses a whole list, this holds only the high word of
    /// the address, and the low word is 0.
    pub ea: u64,
    /// Why CellGov does not run the command.
    #[source]
    pub refusal: MfcRefusal,
}

/// Why CellGov does not run an MFC command of an SPU behind an area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MfcRefusal {
    /// The MFC refuses the command and raises a class 0 interrupt. CellGov
    /// does not model that interrupt.
    #[error("the MFC refuses it: {0}")]
    Invalid(#[source] MfcCommandError),
    /// The effective address gets no page. For a fault, the MFC raises a
    /// class 1 interrupt, which CellGov does not model.
    #[error("{0}")]
    Translation(#[source] MfcTranslationError),
    /// The command reads a local-store byte that nothing wrote, and no
    /// source gives the byte.
    #[error("it reads the local store at 0x{0:05x}, which nothing wrote")]
    UnwrittenLocalStore(u32),
    /// CellGov does not run the command for this reason.
    #[error("{0}")]
    Unmodelled(&'static str),
}

impl MfcRefusal {
    /// The part of the MFC that CellGov does not model.
    pub const fn gap(&self) -> Gap {
        match self {
            Self::Invalid(_) => Gap::not_modelled(
                System::Spu,
                "the class 0 interrupt of a refused MFC command",
            ),
            Self::Translation(error) => error.gap(),
            Self::UnwrittenLocalStore(_) => Gap::not_modelled(
                System::Spu,
                "the value of a local store byte that nothing wrote",
            ),
            Self::Unmodelled(reason) => {
                Gap::not_modelled(System::Spu, "an MFC command").when(reason)
            }
        }
    }
}

/// The word that `MFC_DAR` holds after a transfer of `len` bytes at the
/// effective address `ea` that raised no fault: the address of the first byte
/// that the transfer moves in its last line.
///
/// For a transfer of more than one line, the word is CellGov's choice. A put
/// that runs into a read-only page leaves the address of the first byte of
/// that page, so the register follows the parts of a transfer. No source says
/// that the MFC translates each line of a page. CellGov chose one translation
/// per line, because the DMA controller keeps only the lines that it still has
/// to move. One description of the DMA flow can mean one translation for all
/// the lines of a page.
///
/// [CBE-Handbook p:114 s:4.3.5.3] The MFC stores the effective address of each DMA command in MFC_DAR during translation.
/// [CBE-Handbook p:285 s:9.8.3.1] The DMA controller unrolls a transfer into transfers of a cache line, and does not keep the original request.
/// [Kistler2006 p:16 s:DMA flow] The DMA controller has a command translated first, and unrolls it into bus requests after that.
///
/// Facts: `hw.mfc.translation.put_into_read_only_page_dar`.
pub fn last_translated_address(ea: u64, len: u64) -> u64 {
    let last = ea.saturating_add(len.saturating_sub(1));
    ea.max(last & !(RESERVATION_LINE_BYTES - 1))
}

#[cfg(test)]
#[path = "tests/area_mfc_tests.rs"]
mod tests;

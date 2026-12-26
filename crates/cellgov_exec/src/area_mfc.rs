//! What an SPU behind the area of a physical SPU asks the runtime when it
//! issues its own MFC command, and why CellGov does not run a command.

use cellgov_dma::{DmaRequest, MfcCommandError};
use cellgov_mem::ByteRange;

use crate::mfc_translation::{MfcAccess, MfcTranslationError};

/// The MFC of the area of a physical SPU, as a step of its SPU sees it.
pub trait AreaMfc: core::fmt::Debug {
    /// Whether `MFC_CNTL` leaves the command queues in normal operation.
    ///
    /// [CBEA p:227 s:15.10] A suspended queue takes commands and runs none, and a queue in the purge state takes none.
    fn queues_run(&self) -> bool;

    /// The main storage that a command reaches with `access` at the `len`
    /// bytes from the effective address `ea`.
    ///
    /// # Errors
    ///
    /// Returns why CellGov does not run the command.
    fn main_storage(
        &self,
        ea: u64,
        len: u64,
        access: MfcAccess,
    ) -> Result<AreaMainStorage, MfcRefusal>;

    /// Checks that a queued get of the MFC writes the local-store byte at
    /// `lsa` before the command `put` reads it.
    ///
    /// # Errors
    ///
    /// Returns [`MfcRefusal::UnwrittenLocalStore`] when no queued get writes
    /// the byte, and [`MfcRefusal::Unmodelled`] when `put` can read it first.
    fn queued_byte(&self, put: &DmaRequest, lsa: u32) -> Result<(), MfcRefusal>;
}

/// The main storage of one MFC command.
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
    #[error("CellGov does not run it, because {0}")]
    Unmodelled(&'static str),
}

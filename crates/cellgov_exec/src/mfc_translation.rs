//! The address translation of an SPE's MFC, as the runtime asks for it.
//!
//! The runtime holds the registers of the MFC. The search of the hashed
//! page table belongs to the PPU model, which the runtime does not name, so
//! the caller that builds the machine gives the runtime an [`MfcTranslator`].

use cellgov_diag::{Gap, System};
use cellgov_mem::{ByteRange, GuestMemory};
use cellgov_ps3_abi::hw::ppu_supervisor::SLB_VALID;
use cellgov_ps3_abi::hw::spu_slb::MFC_SLB_ENTRIES;

/// What an MFC command does with the main storage it reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MfcAccess {
    /// The command reads main storage.
    Get,
    /// The command writes main storage.
    Put,
}

/// One entry of the segment lookaside buffer (SLB) of an MFC.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MfcSlbEntry {
    /// The doubleword of `SLB_ESID`: the ESID and V.
    pub esid: u64,
    /// The doubleword of `SLB_VSID`: the VSID and the segment's flags.
    pub vsid: u64,
}

impl MfcSlbEntry {
    /// Whether V is 1.
    pub fn valid(&self) -> bool {
        self.esid & SLB_VALID != 0
    }
}

/// The registers of an MFC that translate the address of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MfcTranslationRegisters {
    /// The SLB entries, by index.
    pub slb: [MfcSlbEntry; MFC_SLB_ENTRIES],
    /// `MFC_SDR`: the page table's real address and size.
    pub sdr: u64,
    /// The two large page sizes, as HID6\[LB\] gives them to a PPE.
    ///
    /// [CBE-Handbook p:111 s:4.3.5.3] Table 4-13: SMM_HID bits 0:1 size the pages with LP 0 and bits 2:3 those with LP 1, where 00 is 16 MB, 01 is 1 MB and 10 is 64 KB.
    pub page_sizes: u8,
    /// `MFC_SR1` PR: the MFC accesses pages in problem state.
    pub problem_state: bool,
}

/// The page that translates an address of an MFC command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MfcPage {
    /// The page's first effective address.
    pub ea: u64,
    /// The real address of [`Self::ea`].
    pub ra: u64,
    /// The page's length in bytes.
    pub len: u64,
    /// Whether the page is caching-inhibited storage. An atomic command on
    /// such a page raises the MFC data storage interrupt with A of
    /// `MFC_DSISR` set.
    ///
    /// [CBE-Handbook p:116 s:4.3.7] Table 4-15: the atomic access to a caching-inhibited page sets A and suspends the DMA controller.
    pub caching_inhibited: bool,
    /// Each byte of the page table entry that the access changes, with its
    /// new value: R, and C for a put.
    ///
    /// [CBE-Handbook p:108 s:4.3.5.2] The atomic unit stores the update of R or C that a hardware table lookup asks for.
    /// [CBE-Handbook p:109 s:4.3.5.2] A put that hits an entry with C 0 replaces that entry of the translation lookaside buffer.
    pub entry_writes: Vec<(ByteRange, u8)>,
}

/// Why no page translates an address of an MFC command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MfcTranslationError {
    /// No SLB entry holds the segment: the MFC data segment interrupt.
    ///
    /// [CBE-Handbook p:105 s:4.3.3.3] A lookup that no valid entry matches raises a segment interrupt.
    #[error("no SLB entry of the MFC holds the segment of 0x{ea:016x}")]
    Segment {
        /// The effective address.
        ea: u64,
    },
    /// No page table entry holds the page: the MFC data storage interrupt
    /// with M set.
    ///
    /// [CBEA p:220 s:15.5] M of MFC_DSISR is 1 when no page table entry is found.
    #[error("no page table entry holds the page of 0x{ea:016x}")]
    NotFound {
        /// The effective address.
        ea: u64,
    },
    /// The page does not permit the access: the MFC data storage interrupt
    /// with P set.
    ///
    /// [CBEA p:220 s:15.5] P of MFC_DSISR is 1 when the storage protection does not permit the access.
    #[error("the page of 0x{ea:016x} does not permit the access of the MFC")]
    Protection {
        /// The effective address.
        ea: u64,
    },
    /// The model gives no answer for this reason.
    #[error("the MFC translation of 0x{ea:016x}: {what}")]
    Unmodelled {
        /// The effective address.
        ea: u64,
        /// The reason.
        what: &'static str,
    },
}

impl MfcTranslationError {
    /// The part of the MFC that CellGov does not model.
    pub const fn gap(&self) -> Gap {
        const INTERRUPT: Gap =
            Gap::not_modelled(System::Spu, "the class 1 interrupt of an MFC command");
        match self {
            Self::Segment { .. } => INTERRUPT.when("no SLB entry holds the segment"),
            Self::NotFound { .. } => INTERRUPT.when("no page table entry holds the page"),
            Self::Protection { .. } => INTERRUPT.when("the page does not permit the access"),
            Self::Unmodelled { what, .. } => {
                Gap::not_modelled(System::Spu, "the address translation of an MFC command")
                    .when(what)
            }
        }
    }
}

/// The search of the page table in `memory` for the page of an effective
/// address, with the registers of the MFC. The search writes no memory.
///
/// # Errors
///
/// Returns the fault of the access, or [`MfcTranslationError::Unmodelled`].
pub type MfcTranslator = fn(
    registers: &MfcTranslationRegisters,
    memory: &GuestMemory,
    ea: u64,
    access: MfcAccess,
) -> Result<MfcPage, MfcTranslationError>;

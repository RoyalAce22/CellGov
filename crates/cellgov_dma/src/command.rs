//! MFC command parameters and the checks the MFC makes on them.
//!
//! [`validate`] checks the parameters that the MFC latches at issue.
//! The queue acts on the result when it reaches the command.
//!
//! [CBEA p:57 s:7.2] an unaligned DMA suspends queue processing and raises a DMA alignment interrupt; Table 7-6 lists the command and alignment errors.
//! [CBEA p:113 s:9.1.1] the parameters' validity is checked asynchronous to the instruction stream.

use cellgov_ps3_abi::hw::spu::{
    MfcCmd, MFC_ADDRESS_LOW_BITS, MFC_CLASS0_ALIGNMENT, MFC_CLASS0_INVALID_COMMAND, MFC_GETLLAR,
    MFC_LIST_ADDRESS_LOW_BITS, MFC_LIST_ELEMENT_BYTES, MFC_PUTLLC, MFC_PUTLLUC, MFC_SDCRF,
    MFC_SDCRST, MFC_SDCRT, MFC_SDCRTST, MFC_SDCRZ, MFC_SIZE_RESERVED_MASK, MFC_SNDSIG_SIZE,
    MFC_TAG_ID_RESERVED_MASK, MFC_TRANSFER_SIZE_MAX,
};

/// The parameter channels an MFC command latches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MfcParameters {
    /// `MFC_LSA`: the local-store address.
    pub lsa: u32,
    /// `MFC_EAH`: the effective address's high word.
    pub eah: u32,
    /// `MFC_EAL`: the effective address's low word, or a list's address.
    pub eal: u32,
    /// `MFC_Size`: the transfer size, or a list's size.
    pub size: u32,
    /// `MFC_TagID`: the tag group, as the guest wrote it.
    pub tag: u32,
}

impl MfcParameters {
    /// The 64-bit effective address `MFC_EAH || MFC_EAL`.
    pub const fn ea(self) -> u64 {
        (self.eah as u64) << 32 | self.eal as u64
    }
}

/// Which rows of Table 7-6 a command answers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MfcCommandClass {
    /// A put or get and their fenced and barrier forms.
    Transfer,
    /// A sndsig and its forms.
    SendSignal,
    /// A list put or get.
    List,
    /// getllar, putllc and putlluc.
    Atomic,
    /// mfcsync, mfceieio and barrier.
    Synchronization,
    /// The SL1 storage control commands that check their parameters:
    /// sdcrz, sdcrst and sdcrf.
    StorageControl,
}

/// Which MFC interrupt a refused command raises.
///
/// [CBEA p:263 s:21.4 Table 21-3] the DMA alignment and invalid DMA command interrupts are class 0; the MFC data-segment and data-storage interrupts are class 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MfcExceptionClass {
    /// A DMA alignment error.
    Alignment,
    /// An invalid DMA command.
    InvalidCommand,
    /// An effective address outside every segment.
    DataSegment,
    /// An effective address with no mapping, or one the access may not use.
    DataStorage,
}

impl MfcExceptionClass {
    /// The class's bit in the class 0 interrupt status register.
    ///
    /// `None` for a class 1 exception, which has no bit in that register.
    pub const fn class0_status_bit(self) -> Option<u64> {
        match self {
            Self::Alignment => Some(MFC_CLASS0_ALIGNMENT),
            Self::InvalidCommand => Some(MFC_CLASS0_INVALID_COMMAND),
            Self::DataSegment | Self::DataStorage => None,
        }
    }
}

/// Why the MFC refuses a command.
///
/// - An opcode or parameter fails one row of Table 7-6.
/// - An effective address does not translate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum MfcCommandError {
    /// `MFC_TagID` sets a reserved bit, bits 0:26.
    #[error("tag 0x{0:08x} sets reserved bits")]
    ReservedTagBits(u32),
    /// `MFC_Size` sets a reserved bit, bits 0:16.
    #[error("size 0x{0:08x} sets reserved bits")]
    ReservedSizeBits(u32),
    /// A transfer or list size above 16 KB.
    #[error("size 0x{0:08x} is above 16 KB")]
    SizeTooLarge(u32),
    /// A transfer size other than 0, 1, 2, 4, 8 or a multiple of 16.
    #[error("transfer size 0x{0:08x} is not 1, 2, 4, 8 or a multiple of 16")]
    SizeUnaligned(u32),
    /// A sndsig size other than 4.
    #[error("sndsig size 0x{0:08x} is not 4")]
    SendSignalSize(u32),
    /// A local-store address not aligned for the transfer size, or a
    /// list's local-store address not doubleword aligned.
    #[error("local-store address 0x{lsa:08x} is not aligned for size 0x{size:08x}")]
    LocalStoreUnaligned {
        /// The local-store address.
        lsa: u32,
        /// The transfer size.
        size: u32,
    },
    /// The effective address's low four bits differ from the
    /// local-store address's.
    #[error("effective address 0x{ea:016x} and local-store address 0x{lsa:08x} differ in their low four bits")]
    AddressLowBitsDiffer {
        /// The local-store address.
        lsa: u32,
        /// The effective address.
        ea: u64,
    },
    /// A list address not doubleword aligned.
    #[error("list address 0x{0:08x} is not doubleword aligned")]
    ListAddressUnaligned(u32),
    /// A list size that is not a multiple of 8.
    #[error("list size 0x{0:08x} is not a multiple of 8")]
    ListSizeUnaligned(u32),
    /// A list element whose transfer crosses the 4 GB area its list's
    /// EAH names.
    #[error("list element at 0x{ea:016x} of {size} bytes crosses its 4 GB area")]
    ListElementCrosses4Gb {
        /// The element's effective address.
        ea: u64,
        /// The element's transfer size.
        size: u32,
    },
    /// An opcode the architecture neither defines nor reserves.
    #[error("opcode 0x{0:04x} is illegal")]
    IllegalOpcode(u32),
    /// An opcode in the reserved range.
    #[error("opcode 0x{0:04x} is reserved")]
    ReservedOpcode(u32),
    /// A defined command the SPU command queue does not accept: one with
    /// an `s` modifier.
    #[error("opcode 0x{0:04x} is a proxy-queue command")]
    ProxyOnlyCommand(u32),
    /// An effective address outside every segment: past the
    /// effective-address space, or one no region backs.
    #[error("effective address 0x{ea:016x} is outside every segment")]
    DataSegment {
        /// The transfer's effective address.
        ea: u64,
    },
    /// An effective address the access may not use: in a backed region it
    /// may not write, or the first byte of the range that no region holds
    /// in an effective segment that the MFC translates.
    #[error("effective address 0x{ea:016x} does not translate for the access")]
    DataStorage {
        /// The first byte the access may not use. It is the transfer's
        /// effective address for a refused write to a backed region, and
        /// the first byte that no region holds for an unbacked range. A
        /// refused put lands the bytes in front of it.
        ea: u64,
    },
    /// An atomic command on caching-inhibited storage. Unlike the other
    /// data-storage errors, it suspends the queues.
    #[error(
        "the atomic command at effective address 0x{ea:016x} reaches caching-inhibited storage"
    )]
    AtomicCachingInhibited {
        /// The first byte of the lock line.
        ea: u64,
    },
}

impl MfcCommandError {
    /// The interrupt the error raises.
    ///
    /// [CBEA p:118 s:9.1.6] a segment fault raises the MFC data-segment interrupt; a mapping fault or a protection violation raises the MFC data-storage interrupt.
    /// [CBEA p:57 s:7.2 Table 7-6] an invalid tag, an invalid opcode and a command the queue does not accept are DMA command errors; the size and address rows are DMA alignment errors.
    pub const fn class(self) -> MfcExceptionClass {
        match self {
            Self::ReservedTagBits(_)
            | Self::IllegalOpcode(_)
            | Self::ReservedOpcode(_)
            | Self::ProxyOnlyCommand(_) => MfcExceptionClass::InvalidCommand,
            Self::ReservedSizeBits(_)
            | Self::SizeTooLarge(_)
            | Self::SizeUnaligned(_)
            | Self::SendSignalSize(_)
            | Self::LocalStoreUnaligned { .. }
            | Self::AddressLowBitsDiffer { .. }
            | Self::ListAddressUnaligned(_)
            | Self::ListSizeUnaligned(_) => MfcExceptionClass::Alignment,
            // The Handbook names no class for the crossing. The model raises
            // the class of an address outside the area it may use.
            Self::DataSegment { .. } | Self::ListElementCrosses4Gb { .. } => {
                MfcExceptionClass::DataSegment
            }
            Self::DataStorage { .. } | Self::AtomicCachingInhibited { .. } => {
                MfcExceptionClass::DataStorage
            }
        }
    }

    /// Whether the MFC finds the error when it translates the effective
    /// address. The other errors are command errors.
    pub const fn is_translation_exception(self) -> bool {
        matches!(
            self.class(),
            MfcExceptionClass::DataSegment | MfcExceptionClass::DataStorage
        )
    }

    /// Whether a raised command with this error suspends both command
    /// queues of its MFC.
    ///
    /// A command error does, and so does an atomic access to
    /// caching-inhibited storage. A segment fault, a page fault and a
    /// protection violation do not.
    ///
    /// [CBEA p:227 s:15.10] a command error suspends the operations of both MFC command queues.
    /// [CBE-Handbook p:284 s:9.8.3.1 Table 9-36] an atomic access to a caching-inhibited page suspends the DMA controller; a segment fault and a protection violation do not.
    /// [CBE-Handbook p:285 s:9.8.3.1 Table 9-36] a page fault does not suspend the DMA controller.
    pub const fn suspends_queues(self) -> bool {
        !self.is_translation_exception() || matches!(self, Self::AtomicCachingInhibited { .. })
    }

    /// A stable code for the error, one per variant, for the queue's
    /// sync-state lanes.
    pub const fn code(self) -> u8 {
        match self {
            Self::ReservedTagBits(_) => 1,
            Self::ReservedSizeBits(_) => 2,
            Self::SizeTooLarge(_) => 3,
            Self::SizeUnaligned(_) => 4,
            Self::SendSignalSize(_) => 5,
            Self::LocalStoreUnaligned { .. } => 6,
            Self::AddressLowBitsDiffer { .. } => 7,
            Self::ListAddressUnaligned(_) => 8,
            Self::IllegalOpcode(_) => 9,
            Self::ReservedOpcode(_) => 10,
            Self::ProxyOnlyCommand(_) => 11,
            Self::DataSegment { .. } => 12,
            Self::DataStorage { .. } => 13,
            Self::ListSizeUnaligned(_) => 14,
            Self::ListElementCrosses4Gb { .. } => 15,
            Self::AtomicCachingInhibited { .. } => 16,
        }
    }
}

/// A command the MFC refuses when it processes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InvalidMfcCommand {
    /// The command word the SPU wrote.
    pub word: u32,
    /// The latched parameters.
    pub params: MfcParameters,
    /// The first check the command fails.
    pub error: MfcCommandError,
}

impl InvalidMfcCommand {
    /// Whether the command is an immediate atomic command, which waits for
    /// no queued command and has no tag group.
    ///
    /// [CBEA p:65 s:7.8] the getllar, putllc and putlluc commands do not wait for the other commands of the queue and have no tag.
    pub const fn is_immediate(&self) -> bool {
        matches!(
            MfcCmd::new(self.word).opcode(),
            MFC_GETLLAR | MFC_PUTLLC | MFC_PUTLLUC
        )
    }

    /// Whether the command is an SL1 storage control command. Unlike the
    /// other tag barriers, it also orders the later commands of its tag
    /// group after itself.
    ///
    /// [CBEA p:62 s:7.7] a later command of the tag group starts only after the storage control command completes.
    pub const fn is_storage_control(&self) -> bool {
        matches!(
            MfcCmd::new(self.word).opcode(),
            MFC_SDCRT | MFC_SDCRTST | MFC_SDCRZ | MFC_SDCRST | MFC_SDCRF
        )
    }
}

/// Checks `params` against the Table 7-6 rows that apply to `class`.
///
/// Tag errors take precedence over alignment errors. Atomic and
/// synchronization commands bypass both checks.
///
/// [CBEA p:57 s:7.2 Table 7-6] footnote 1: the alignment checks do not apply to mfcsync, mfceieio, barrier and the atomic commands; footnote 2: an alignment error might not be reported if a command error is present.
/// [CBEA p:116 s:9.1.4] a transfer size is 0, 1, 2, 4, 8, 16 or a multiple of 16, up to 16 KB.
///
/// # Errors
///
/// The first [`MfcCommandError`] the parameters fail.
pub fn validate(class: MfcCommandClass, params: MfcParameters) -> Result<(), MfcCommandError> {
    if matches!(
        class,
        MfcCommandClass::Atomic | MfcCommandClass::Synchronization
    ) {
        return Ok(());
    }
    if params.tag & MFC_TAG_ID_RESERVED_MASK != 0 {
        return Err(MfcCommandError::ReservedTagBits(params.tag));
    }
    if params.size & MFC_SIZE_RESERVED_MASK != 0 {
        return Err(MfcCommandError::ReservedSizeBits(params.size));
    }
    if params.size > MFC_TRANSFER_SIZE_MAX {
        return Err(MfcCommandError::SizeTooLarge(params.size));
    }
    match class {
        MfcCommandClass::List => {
            // [CBEA p:57 s:7.2 Table 7-6] a list's local-store address is doubleword aligned, and so is its list address.
            if params.lsa & MFC_LIST_ADDRESS_LOW_BITS != 0 {
                return Err(MfcCommandError::LocalStoreUnaligned {
                    lsa: params.lsa,
                    size: params.size,
                });
            }
            if params.eal & MFC_LIST_ADDRESS_LOW_BITS != 0 {
                return Err(MfcCommandError::ListAddressUnaligned(params.eal));
            }
            // [CBEA p:116 s:9.1.4] a list size is a multiple of 8 bytes up to 16 KB; an invalid size raises the DMA alignment interrupt.
            if !params.size.is_multiple_of(MFC_LIST_ELEMENT_BYTES) {
                return Err(MfcCommandError::ListSizeUnaligned(params.size));
            }
            Ok(())
        }
        MfcCommandClass::SendSignal if params.size != MFC_SNDSIG_SIZE => {
            Err(MfcCommandError::SendSignalSize(params.size))
        }
        MfcCommandClass::Transfer | MfcCommandClass::SendSignal => {
            let alignment = match params.size {
                0 | 1 => 1,
                2 | 4 | 8 => params.size,
                size if size.is_multiple_of(16) => 16,
                size => return Err(MfcCommandError::SizeUnaligned(size)),
            };
            if !params.lsa.is_multiple_of(alignment) {
                return Err(MfcCommandError::LocalStoreUnaligned {
                    lsa: params.lsa,
                    size: params.size,
                });
            }
            let low = u64::from(MFC_ADDRESS_LOW_BITS);
            if params.ea() & low != u64::from(params.lsa) & low {
                return Err(MfcCommandError::AddressLowBitsDiffer {
                    lsa: params.lsa,
                    ea: params.ea(),
                });
            }
            Ok(())
        }
        // [CBEA p:57 s:7.2 Table 7-6] the size and address requirements of the SL1 commands are implementation specific.
        // No document gives the CBE's requirements, so the model checks no
        // alignment here.
        MfcCommandClass::StorageControl => Ok(()),
        MfcCommandClass::Atomic | MfcCommandClass::Synchronization => Ok(()),
    }
}

#[cfg(test)]
#[path = "tests/command_tests.rs"]
mod tests;

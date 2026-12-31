//! The outcome of one SPU step and the faults it can raise.

use cellgov_effects::Effect;
use cellgov_exec::{ChannelPort, RefusedMfcCommand, YieldReason};

use crate::stop::SpuStopKind;

/// Tells the caller how to complete an SPU instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpuStepOutcome {
    /// Advance PC by 4 and continue.
    Continue,
    /// The instruction sets the PC. The caller leaves the PC at that address.
    Branch,
    /// Yield to runtime with Effects.
    Yield {
        /// Effects to commit.
        effects: Vec<Effect>,
        /// Cause of the yield.
        reason: YieldReason,
    },
    /// Memory read the caller must service from the committed snapshot.
    ///
    /// The caller copies `size` bytes from `ea` into LS at `lsa`. When
    /// `acquire_line` is set (MFC_GETLLAR), the caller then:
    /// - installs the reservation,
    /// - sets the atomic status to `MFC_ATOMIC_STAT_G`,
    /// - emits an `Effect::ReservationAcquire` for that line.
    MemoryRead {
        /// Guest effective address to read from. For a line read this
        /// is the line's own address, whatever the guest wrote.
        ea: u64,
        /// Local store destination address.
        lsa: u32,
        /// Number of bytes to read.
        size: u32,
        /// Canonical line address to install a reservation for, or `None`.
        acquire_line: Option<u64>,
    },
    /// Instruction caused an architecture fault.
    Fault(SpuFault),
    /// The instruction stopped the SPU. The caller records the stop in
    /// [`crate::state::SpuState::stop`] and moves the PC to the resume
    /// address.
    Stop {
        /// What stopped the SPU.
        kind: SpuStopKind,
        /// The instruction's 14-bit signal field, or zero.
        signal: u16,
    },
}

impl SpuStepOutcome {
    /// Returns an empty slice unless the instruction yields to commit effects.
    #[inline]
    pub fn effects(&self) -> &[Effect] {
        match self {
            Self::Yield { effects, .. } => effects,
            Self::Continue
            | Self::Branch
            | Self::MemoryRead { .. }
            | Self::Fault(_)
            | Self::Stop { .. } => &[],
        }
    }
}

/// SPU-specific fault categories.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpuFault {
    /// LS access outside valid range.
    #[error("SPU LS access out of range at 0x{0:08x}")]
    LsOutOfRange(u32),
    /// Unsupported channel operation.
    #[error("SPU unsupported channel {} 0x{channel:02x}", if *is_write { "wrch" } else { "rdch" })]
    UnsupportedChannel {
        /// Channel number.
        channel: u8,
        /// Whether it was a read or write.
        is_write: bool,
    },
    /// A defined MFC command the SPU queue accepts and this model does
    /// not run. The model runs every such command, so no defined opcode
    /// reaches it.
    ///
    /// The variant carries the whole 32-bit word, class ids included.
    #[error("SPU unsupported MFC command word 0x{0:08x}")]
    UnsupportedMfcCommand(u32),
    /// A channel whose capacity the model does not know.
    #[error("SPU unsupported channel rchcnt 0x{0:02x}")]
    UnsupportedChannelCount(u8),
    /// A channel access whose stall no event can end: a tag-status
    /// read with no update request, which only an interrupt could end.
    #[error("SPU channel 0x{0:02x} access stalls")]
    ChannelStall(u8),
    /// A tag-status update request with a reserved value.
    ///
    /// The word is the value the guest wrote.
    #[error("SPU reserved tag-status update request 0x{0:08x}")]
    ReservedTagUpdate(u32),
    /// A cflts or cfltu whose undefined scale puts a slot 256 or more
    /// past the saturation point, where the console's result depends on
    /// more than the slot's input.
    ///
    /// The byte is the I8 field.
    #[error("SPU conversion I8 {0} puts a slot 256 or more past the saturation point")]
    UndefinedConversionScale(u8),
    /// A getllar, putllc or putlluc whose line holds a byte that a device
    /// owns. The device writes the byte with no guest instruction behind
    /// the write, so its value is not known.
    ///
    /// The address is the first owned byte of the line.
    #[error("SPU atomic command line holds the device-owned byte 0x{0:x}")]
    DeviceOwnedLine(u64),
    /// A load or a fetch of an SPU behind the area of a physical SPU
    /// reaches a local-store byte that nothing wrote. No source gives the
    /// byte.
    ///
    /// The address is the first such byte.
    #[error("not modelled: a read of the SPU local store at 0x{0:05x}, which no store wrote")]
    UnwrittenLocalStore(u32),
    /// An MFC command of an SPU behind the area of a physical SPU that
    /// CellGov does not run. The command had no effect.
    #[error("{0}")]
    RefusedMfcCommand(#[source] RefusedMfcCommand),
    /// An instruction or an interrupt check of an SPU behind the area of a
    /// physical SPU depends on this half of a channel, and no source gives
    /// its word.
    #[error("not modelled: the word of SPU channel port {0:?}")]
    UnsourcedChannel(ChannelPort),
    /// A write of this count to `SPU_WrDec` while `MFC_CNTL[Dh]` halts the
    /// decrementer. No source says whether the count loads.
    #[error("SPU_WrDec of 0x{0:08x} while MFC_CNTL halts the decrementer")]
    DecrementerHalted(u32),
}

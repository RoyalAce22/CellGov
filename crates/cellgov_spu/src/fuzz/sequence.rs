//! Defines bounded SPU programs that exercise dependencies between instructions.

use crate::state::SpuState;
use cellgov_ps3_abi::hw::spu;
use cellgov_sync::ReservedLine;

use crate::instruction::{SpuInstruction, SpuInstructionKind};

use super::types::{SpuGenerationDescriptor, SpuGenerationError, SpuOperandClass};

/// The opcode the refused-command interaction issues: x'00D8', which no
/// table of the architecture defines.
///
/// [CBEA p:308 s:Appendix D Table D-5] the atomic commands are getllar, putllc, putlluc and putqlluc; no get lock-line unconditional command exists.
pub const REFUSED_MFC_OPCODE: u32 = 0xD8;

/// The message the mailbox interaction finds waiting.
pub const SEQUENCE_MAILBOX_MESSAGE: u32 = 0x5EED_0001;

/// A bounded interaction that requires a specific SPU instruction order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SpuSequenceInteraction {
    /// Stage a channel value before reading channel status.
    Channel,
    /// Read the message waiting in the inbound mailbox.
    Mailbox,
    /// Stage an address and then enqueue DMA.
    Dma,
    /// Stage a DMA GET that leaves an unresolved transfer.
    DmaGet,
    /// Request an atomic memory read for the caller to service.
    MemoryRead,
    /// Stage an address and attempt a conditional store.
    Reservation,
    /// Store a quadword and then load that address.
    LocalStore,
    /// Issue an MFC opcode the architecture does not define, after a
    /// legal instruction. The SPU queue refuses it as an invalid command.
    RefusedMfcCommand,
    /// Branch across a decoy word to the next fetchable word.
    Branch,
    /// Reach a terminating STOP after a preceding instruction.
    Stop,
    /// Issue a get, then wait for its tag group to complete.
    TagWait,
    /// Take a reservation with getllar, then store the line with putllc.
    /// Read the atomic status after each command.
    ReserveStore,
    /// Enable signal-notification 1 as an event, wait for it, then
    /// acknowledge it.
    EventWait,
    /// Write one message more than the outbound mailbox holds, then read
    /// one message more than the inbound mailbox holds.
    MailboxDrain,
}

impl SpuSequenceInteraction {
    /// The interactions that wait on an MFC command, an event or a mailbox.
    pub const FACILITIES: [Self; 4] = [
        Self::TagWait,
        Self::ReserveStore,
        Self::EventWait,
        Self::MailboxDrain,
    ];

    /// Lists the interaction families in stable generator order.
    pub const ALL: [Self; 14] = [
        Self::Channel,
        Self::Mailbox,
        Self::Dma,
        Self::DmaGet,
        Self::MemoryRead,
        Self::Reservation,
        Self::LocalStore,
        Self::RefusedMfcCommand,
        Self::Branch,
        Self::Stop,
        Self::TagWait,
        Self::ReserveStore,
        Self::EventWait,
        Self::MailboxDrain,
    ];

    /// Removes one trailing decoy and preserves the instructions required by the interaction.
    pub fn shrink_words(self, words: &[u32]) -> Option<Vec<u32>> {
        let essential = match self {
            Self::TagWait | Self::ReserveStore => 5,
            Self::MailboxDrain => 4,
            Self::Branch | Self::Channel | Self::EventWait => 3,
            _ => 2,
        };
        if words.len() <= essential
            || !matches!(
                crate::decode::decode(*words.last()?),
                Ok(SpuInstruction::Nop { .. })
            )
        {
            return None;
        }
        Some(words[..words.len() - 1].to_vec())
    }

    /// Prepares register and channel inputs for the selected dependency.
    pub fn prepare_state(self, state: &mut SpuState, data_base: u32) {
        // [Wang2024 p:340:16 s:3.8] Every generation step establishes the preconditions its instructions need, so the program is well defined.
        match self {
            Self::Channel | Self::Dma | Self::DmaGet | Self::MemoryRead | Self::Reservation => {
                state.set_reg_word_splat(1, data_base);
                state.set_reg_word_splat(
                    2,
                    match self {
                        Self::Dma => spu::MFC_PUT,
                        Self::DmaGet => spu::MFC_GET,
                        Self::MemoryRead => spu::MFC_GETLLAR,
                        Self::Channel => spu::MFC_TAG_UPDATE_IMMEDIATE,
                        Self::Reservation => spu::MFC_PUTLLC,
                        _ => data_base,
                    },
                );
                state.channels.mfc_lsa = data_base + cellgov_sync::RESERVATION_LINE_BYTES as u32;
                state.channels.mfc_eal = data_base;
                state.set_reservation(Some(ReservedLine::containing(u64::from(data_base))));
            }
            Self::LocalStore => {
                state.set_reg_word_splat(2, data_base);
                state.set_reg(1, std::array::from_fn(|index| index as u8 + 1));
            }
            Self::RefusedMfcCommand => {
                state.set_reg_word_splat(2, REFUSED_MFC_OPCODE);
            }
            Self::Mailbox => state.channels.in_mbox = vec![SEQUENCE_MAILBOX_MESSAGE],
            Self::Branch | Self::Stop => {}
            Self::TagWait | Self::ReserveStore => {
                state.set_reg_word_splat(1, data_base);
                state.channels.mfc_lsa = data_base + cellgov_sync::RESERVATION_LINE_BYTES as u32;
                state.channels.mfc_eah = 0;
                state.channels.mfc_eal = data_base;
                state.channels.mfc_size = cellgov_sync::RESERVATION_LINE_BYTES as u32;
                state.channels.mfc_tag_id = 0;
                if self == Self::TagWait {
                    state.set_reg_word_splat(2, spu::MFC_GET);
                    state.set_reg_word_splat(4, 1);
                    state.set_reg_word_splat(5, spu::MFC_TAG_UPDATE_ALL);
                } else {
                    state.set_reg_word_splat(2, spu::MFC_GETLLAR);
                    state.set_reg_word_splat(4, spu::MFC_PUTLLC);
                    state.set_reservation(None);
                }
            }
            Self::EventWait => state.set_reg_word_splat(4, spu::event::S1),
            Self::MailboxDrain => {
                state.set_reg_word_splat(4, SEQUENCE_MAILBOX_MESSAGE ^ 1);
                state.set_reg_word_splat(5, SEQUENCE_MAILBOX_MESSAGE ^ 2);
                state.channels.in_mbox = vec![SEQUENCE_MAILBOX_MESSAGE];
            }
        }
    }

    /// Encodes the minimal program and its decoy words from typed descriptors.
    ///
    /// # Errors
    ///
    /// Returns a generation error if a required kind or operand is unavailable.
    pub fn words(
        self,
        descriptors: &[SpuGenerationDescriptor],
    ) -> Result<Vec<u32>, SpuGenerationError> {
        use SpuInstructionKind as K;
        let word = |kind, operands: &[(SpuOperandClass, usize, u32)]| {
            let descriptor = descriptors
                .iter()
                .find(|descriptor| descriptor.kind == kind)
                .ok_or(SpuGenerationError::MissingSequenceKind { kind })?;
            let mut values = descriptor.canonical_parameters();
            for &(class, occurrence, value) in operands {
                let index = descriptor
                    .operands
                    .iter()
                    .enumerate()
                    .filter(|(_, field)| field.class == class)
                    .nth(occurrence)
                    .map(|(index, _)| index)
                    .ok_or(SpuGenerationError::InvalidOperands)?;
                values[index] = value;
            }
            descriptor.encode(&values)
        };
        let reg = SpuOperandClass::Register;
        let channel = SpuOperandClass::Channel;
        let immediate = SpuOperandClass::Immediate;
        let wrch = |source, selector| word(K::Wrch, &[(reg, 0, source), (channel, 0, selector)]);
        let rdch = |target, selector: u8| {
            word(
                K::Rdch,
                &[(reg, 0, target), (channel, 0, u32::from(selector))],
            )
        };
        let program = match self {
            Self::Channel => vec![
                wrch(1, u32::from(spu::MFC_LSA))?,
                // [CBE-Handbook p:460 s:17.10.4] Read tag status only after a tag-update request.
                wrch(2, u32::from(spu::MFC_WR_TAG_UPDATE))?,
                word(
                    K::Rdch,
                    &[(reg, 0, 3), (channel, 0, u32::from(spu::MFC_RD_TAG_STAT))],
                )?,
            ],
            Self::Mailbox => vec![
                word(K::Nop, &[])?,
                word(
                    K::Rdch,
                    &[(reg, 0, 3), (channel, 0, u32::from(spu::SPU_RD_IN_MBOX))],
                )?,
            ],
            Self::Dma | Self::DmaGet | Self::MemoryRead => vec![
                wrch(1, u32::from(spu::MFC_LSA))?,
                wrch(2, u32::from(spu::MFC_CMD))?,
            ],
            Self::Reservation => vec![
                wrch(1, u32::from(spu::MFC_LSA))?,
                wrch(2, u32::from(spu::MFC_CMD))?,
            ],
            Self::LocalStore => vec![
                word(K::Stqd, &[(reg, 0, 1), (reg, 1, 2)])?,
                word(K::Lqd, &[(reg, 0, 3), (reg, 1, 2)])?,
            ],
            Self::RefusedMfcCommand => {
                vec![word(K::Nop, &[])?, wrch(2, u32::from(spu::MFC_CMD))?]
            }
            Self::Branch => vec![
                word(K::Br, &[(immediate, 0, 2)])?,
                word(K::Il, &[(reg, 0, 5), (immediate, 0, 7)])?,
                word(K::Nop, &[])?,
            ],
            Self::Stop => vec![word(K::Nop, &[])?, word(K::Stop, &[])?],
            Self::TagWait => vec![
                wrch(1, u32::from(spu::MFC_LSA))?,
                wrch(2, u32::from(spu::MFC_CMD))?,
                wrch(4, u32::from(spu::MFC_WR_TAG_MASK))?,
                // [CBE-Handbook p:460 s:17.10.4] Read tag status only after a tag-update request.
                wrch(5, u32::from(spu::MFC_WR_TAG_UPDATE))?,
                rdch(3, spu::MFC_RD_TAG_STAT)?,
            ],
            Self::ReserveStore => vec![
                wrch(1, u32::from(spu::MFC_LSA))?,
                wrch(2, u32::from(spu::MFC_CMD))?,
                rdch(3, spu::MFC_RD_ATOMIC_STAT)?,
                wrch(4, u32::from(spu::MFC_CMD))?,
                rdch(5, spu::MFC_RD_ATOMIC_STAT)?,
            ],
            Self::EventWait => vec![
                wrch(4, u32::from(spu::SPU_WR_EVENT_MASK))?,
                rdch(3, spu::SPU_RD_EVENT_STAT)?,
                wrch(3, u32::from(spu::SPU_WR_EVENT_ACK))?,
            ],
            Self::MailboxDrain => vec![
                wrch(4, u32::from(spu::SPU_WR_OUT_MBOX))?,
                wrch(5, u32::from(spu::SPU_WR_OUT_MBOX))?,
                rdch(3, spu::SPU_RD_IN_MBOX)?,
                rdch(6, spu::SPU_RD_IN_MBOX)?,
            ],
        };
        Ok(program)
    }
}

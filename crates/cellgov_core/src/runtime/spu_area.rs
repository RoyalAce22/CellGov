//! The areas of the physical SPUs in the real address space of a kernel run.
//!
//! An area holds the SPU's local store, its problem state registers and its
//! privilege 2 registers. Behind each area is an SPU unit of the registry.
//! The windows of [`SPU_AREA_WINDOWS`] hold the bytes that a load gets. A
//! committed store reaches the unit, and then the runtime rewrites the
//! registers of the area. It also rewrites those of each started SPU before
//! a step of another unit. [`Runtime::refused_spu_area_access`] names each
//! access that the model does not answer.
//!
//! Eight modules hold other parts of an area:
//! - `spu_run`: the start of the unit, and what follows from its steps;
//! - `spu_reset`: lv1's reset of an SPU that it takes back;
//! - `spu_control`: `SPU_PrivCntl`, `SPU_LSLR` and `MFC_MSSync`;
//! - `spu_commands`: the main storage of the SPU's own MFC commands;
//! - `spu_channels`: the registers that reach the SPU's channels, and the
//!   loads that take a message of an outbound mailbox;
//! - `spu_proxy`: the registers that queue an MFC proxy command;
//! - `spu_slb`: the registers of the SLB, and the translation of the MFC;
//! - `spu_privilege_1`: the registers that only the hypervisor accesses.
//!
//! Facts: `topic:hw.spu.area_registers`, `topic:hw.spu.area_reset`,
//! `topic:hw.spu.area_start`.

use std::collections::BTreeMap;

use cellgov_diag::{Gap, System};
use cellgov_dma::MfcCommandError;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    MfcTranslationError, MfcTranslator, ProblemStateError, SignalNotifier, UnitStatus,
};
use cellgov_mem::lanes::{self, source, LaneValue, ObjectLanes};
use cellgov_mem::{ByteRange, GuestAddr, MemError};
use cellgov_ps3_abi::hw::spu::{
    MFC_MSSYNC_OFFSET, SPU_IN_MBOX_DEPTH, SPU_IN_MBOX_OFFSET, SPU_LS_SIZE, SPU_MBOX_STAT_OFFSET,
    SPU_NPC_OFFSET, SPU_OUT_MBOX_OFFSET, SPU_RUN_CNTL_OFFSET, SPU_RUN_CNTL_RUN_REQUEST,
    SPU_SIG_NOTIFY_1_OFFSET, SPU_SIG_NOTIFY_2_OFFSET, SPU_STATUS_OFFSET, SPU_STATUS_R,
};
use cellgov_ps3_abi::hw::spu_area::{
    kept_bits, MFC_CNTL_DH, MFC_CNTL_OFFSET, MFC_CNTL_PC, MFC_CNTL_PS, MFC_CNTL_Q, MFC_CNTL_R,
    MFC_CNTL_SC, MFC_CNTL_SM, MFC_CNTL_SS, SPU_CFG_OFFSET, SPU_CFG_READ_BITS, SPU_CHNL_CNT_OFFSET,
    SPU_CHNL_DATA_OFFSET, SPU_CHNL_INDEX_OFFSET, SPU_LSLR_OFFSET, SPU_OUT_INTR_MBOX_OFFSET,
    SPU_PRIV_CNTL_OFFSET,
};
use cellgov_ps3_abi::hw::spu_proxy::{
    MFC_CMD_STATUS_OFFSET, MFC_EAL_OFFSET, MFC_EA_OFFSET, MFC_LSA_OFFSET, MFC_PROXY_COMMAND_OFFSET,
    MFC_QSTATUS_OFFSET, PRXY_QUERY_MASK_OFFSET, PRXY_QUERY_TYPE_OFFSET, PRXY_TAG_STATUS_OFFSET,
};
use cellgov_ps3_abi::hw::spu_slb::{
    SLB_ESID_OFFSET, SLB_INDEX_OFFSET, SLB_INVALIDATE_ALL_OFFSET, SLB_INVALIDATE_ENTRY_OFFSET,
    SLB_VSID_OFFSET,
};
use cellgov_ps3_abi::lv1::spe::{
    LOGICAL_SPE_AREA_SIZE, LOGICAL_SPE_PRIV2_OFFSET, LOGICAL_SPE_PROBLEM_OFFSET,
};
use cellgov_ps3_abi::lv2::spu::SPU_CFG_SIGNAL_MODE_BITS;
use cellgov_sync::MailboxId;
use cellgov_trace::HostWriter;

use crate::registry::UnitRegistry;

use super::spaces::AddressSpaceId;
use super::spu_channels::{ChannelAccess, ChannelHalf, OutboundMailbox, CHANNEL_NUMBER_BITS};
use super::spu_commands::RefusedSpuMfc;
use super::spu_control::{ControlRegister, ControlState};
use super::spu_privilege_1::InterruptStatus;
use super::spu_proxy::{ProxyCommands, ProxyRegister, ProxySequence};
use super::spu_slb::{MfcSlb, SlbRegister};
use super::{Runtime, RuntimeStep};

/// The label of each window of an area.
pub const SPU_AREA_LABEL: &str = "spu_area";

const LS_SIZE: u64 = SPU_LS_SIZE as u64;

/// The bits of `SPU_NPC` that a store can set: the word address in local
/// store and IE.
///
/// [CBEA p:96 s:8.5.3] bits 0:29 hold the local storage address, and bit 31 is IE.
const NPC_BITS: u64 = (LS_SIZE - 1) & !0b10;

/// The bits of `MFC_CNTL` that a store can set.
const MFC_CNTL_STORE_BITS: u64 = MFC_CNTL_SC | MFC_CNTL_SM | MFC_CNTL_PC | MFC_CNTL_R | MFC_CNTL_DH;

/// A register of an area that the model answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Register {
    Proxy(ProxyRegister),
    OutMbox(OutboundMailbox),
    InMbox,
    MboxStat,
    RunCntl,
    Status,
    Npc,
    Signal(SignalNotifier),
    Slb(SlbRegister),
    MfcControl,
    Control(ControlRegister),
    ChannelIndex,
    Channel(ChannelHalf),
    Config,
}

/// Each register with its offset in the area and its size in bytes, in order
/// of offset.
const REGISTERS: [(Register, u64, u64); 29] = [
    (
        Register::Control(ControlRegister::MultisourceSync),
        problem(MFC_MSSYNC_OFFSET),
        4,
    ),
    proxy_register(ProxyRegister::LocalStoreAddress, MFC_LSA_OFFSET, 4),
    proxy_register(ProxyRegister::EffectiveAddress, MFC_EA_OFFSET, 8),
    proxy_register(ProxyRegister::Command, MFC_PROXY_COMMAND_OFFSET, 8),
    proxy_register(ProxyRegister::QueueStatus, MFC_QSTATUS_OFFSET, 4),
    proxy_register(ProxyRegister::QueryType, PRXY_QUERY_TYPE_OFFSET, 4),
    proxy_register(ProxyRegister::QueryMask, PRXY_QUERY_MASK_OFFSET, 4),
    proxy_register(ProxyRegister::TagStatus, PRXY_TAG_STATUS_OFFSET, 4),
    (
        Register::OutMbox(OutboundMailbox::Message),
        problem(SPU_OUT_MBOX_OFFSET),
        4,
    ),
    (Register::InMbox, problem(SPU_IN_MBOX_OFFSET), 4),
    (Register::MboxStat, problem(SPU_MBOX_STAT_OFFSET), 4),
    (Register::RunCntl, problem(SPU_RUN_CNTL_OFFSET), 4),
    (Register::Status, problem(SPU_STATUS_OFFSET), 4),
    (Register::Npc, problem(SPU_NPC_OFFSET), 4),
    (
        Register::Signal(SignalNotifier::One),
        problem(SPU_SIG_NOTIFY_1_OFFSET),
        4,
    ),
    (
        Register::Signal(SignalNotifier::Two),
        problem(SPU_SIG_NOTIFY_2_OFFSET),
        4,
    ),
    slb_register(SlbRegister::Index, SLB_INDEX_OFFSET),
    slb_register(SlbRegister::Esid, SLB_ESID_OFFSET),
    slb_register(SlbRegister::Vsid, SLB_VSID_OFFSET),
    slb_register(SlbRegister::InvalidateEntry, SLB_INVALIDATE_ENTRY_OFFSET),
    slb_register(SlbRegister::InvalidateAll, SLB_INVALIDATE_ALL_OFFSET),
    (
        Register::MfcControl,
        LOGICAL_SPE_PRIV2_OFFSET + MFC_CNTL_OFFSET,
        8,
    ),
    (
        Register::OutMbox(OutboundMailbox::Interrupt),
        LOGICAL_SPE_PRIV2_OFFSET + SPU_OUT_INTR_MBOX_OFFSET,
        8,
    ),
    (
        Register::Control(ControlRegister::Privileged),
        LOGICAL_SPE_PRIV2_OFFSET + SPU_PRIV_CNTL_OFFSET,
        8,
    ),
    (
        Register::Control(ControlRegister::StorageLimit),
        LOGICAL_SPE_PRIV2_OFFSET + SPU_LSLR_OFFSET,
        8,
    ),
    (
        Register::ChannelIndex,
        LOGICAL_SPE_PRIV2_OFFSET + SPU_CHNL_INDEX_OFFSET,
        8,
    ),
    (
        Register::Channel(ChannelHalf::Count),
        LOGICAL_SPE_PRIV2_OFFSET + SPU_CHNL_CNT_OFFSET,
        8,
    ),
    (
        Register::Channel(ChannelHalf::Data),
        LOGICAL_SPE_PRIV2_OFFSET + SPU_CHNL_DATA_OFFSET,
        8,
    ),
    (
        Register::Config,
        LOGICAL_SPE_PRIV2_OFFSET + SPU_CFG_OFFSET,
        8,
    ),
];

/// The offset in the area of the problem state register at `offset`.
const fn problem(offset: u32) -> u64 {
    LOGICAL_SPE_PROBLEM_OFFSET + offset as u64
}

/// The row of the proxy command register at `offset` of the problem state
/// area.
const fn proxy_register(register: ProxyRegister, offset: u32, size: u64) -> (Register, u64, u64) {
    (Register::Proxy(register), problem(offset), size)
}

/// The row of the SLB register at `offset` of the privilege 2 area.
const fn slb_register(register: SlbRegister, offset: u64) -> (Register, u64, u64) {
    (
        Register::Slb(register),
        LOGICAL_SPE_PRIV2_OFFSET + offset,
        8,
    )
}

/// The parts of an area that the model answers, as offset and size, in order
/// of offset: the local store, then each register.
///
/// Before [`Runtime::open_spu_area`], the caller gives the memory a reserved
/// region at each part and an unmodelled span over the rest of the area.
pub const SPU_AREA_WINDOWS: [(u64, u64); 1 + REGISTERS.len()] = {
    let mut windows = [(0, LS_SIZE); 1 + REGISTERS.len()];
    let mut at = 0;
    while at < REGISTERS.len() {
        windows[at + 1] = (REGISTERS[at].1, REGISTERS[at].2);
        at += 1;
    }
    windows
};

/// The real addresses of one physical SPU's registers and local store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpuAreaBases {
    /// The local store, with the problem state and privilege 2 registers
    /// after it.
    pub area: u64,
    /// The privilege 1 registers, which only the hypervisor accesses.
    pub privilege_1: u64,
}

/// Why the runtime opened no area.
#[derive(Debug, thiserror::Error)]
pub enum SpuAreaError {
    /// The physical SPU has an area already.
    #[error("physical SPU {spu} has an area already")]
    Opened {
        /// The physical SPU.
        spu: u64,
    },
    /// The unit took no stop request, or has no outbound interrupt mailbox.
    #[error("the unit of physical SPU {spu} is no SPU that an area can hold: {source}")]
    Unit {
        /// The physical SPU.
        spu: u64,
        /// The unit's refusal.
        source: ProblemStateError,
    },
    /// The memory holds no reserved region at a window of the area.
    #[error("the area of physical SPU {spu} has no window: {source}")]
    Window {
        /// The physical SPU.
        spu: u64,
        /// The memory's refusal.
        source: MemError,
    },
    /// The unit has an inbound mailbox already.
    #[error("the unit of physical SPU {spu} has an inbound mailbox already")]
    MailboxTaken {
        /// The physical SPU.
        spu: u64,
    },
}

/// Why the model does not answer an access to an SPU's area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SpuAreaRefusal {
    /// A load reaches a byte of the local store that no store wrote. No
    /// source gives the byte.
    #[error("a load of a local store byte that no store wrote")]
    UnwrittenLocalStore,
    /// A load keeps these bits of a register, and no source gives them.
    #[error("the bits 0x{0:x} of the register")]
    UnknownBits(u64),
    /// A load reaches an outbound mailbox that holds no message, and no
    /// source gives the word of the load. The outbound interrupt mailbox
    /// gives its last taken message again, so it has this refusal only when
    /// the area keeps no such message.
    ///
    /// [CBEA p:98 s:8.6.1] A read of an empty SPU outbound mailbox returns undefined information.
    /// [CBEA p:231 s:15.12] So does a read of an empty outbound interrupt mailbox.
    #[error("the outbound mailbox holds no message, so the load gives undefined data")]
    EmptyMailbox,
    /// The access does not reach exactly one whole register.
    #[error("the access is not one access of the whole register")]
    PartialRegister,
    /// A store reaches a register that only loads can access.
    #[error("the register takes no store")]
    ReadOnly,
    /// A store sets these bits, which the model does not take.
    #[error("a store that sets the bits 0x{0:x} of the register")]
    StoreBits(u64),
    /// A store of this word to `SPU_RunCntl` asks for a change of the
    /// isolated state.
    #[error("a store of 0x{0:x} to SPU_RunCntl, which asks the SPU to change its isolated state")]
    RunRequest(u32),
    /// An access to the count or the data of this SPU channel, which the
    /// model does not answer.
    #[error("this register for SPU channel {0}")]
    UnmodelledChannel(u8),
    /// A store of `value` to the count or the data of an SPU channel. The
    /// model does not hold the channel in that state.
    #[error("a store of 0x{value:x} to this register for SPU channel {channel}")]
    ChannelStore {
        /// The channel that `SPU_ChnlIndex` selects.
        channel: u8,
        /// The word of the store.
        value: u32,
    },
    /// A store to `SLB_Invalidate_Entry` names the segment of a valid entry
    /// and not its class. No source gives the effect.
    #[error("an SLB invalidate that names an entry's segment and another class")]
    SlbClass,
    /// A load of `MFC_CMDStatus` finds no whole sequence of parameters for
    /// a proxy command.
    #[error("the stores before the load of MFC_CMDStatus give no MFC proxy command in sequence")]
    ProxySequence,
    /// CellGov does not run the proxy command with this opcode.
    #[error("the MFC proxy command with the opcode 0x{0:x}")]
    ProxyOpcode(u16),
    /// The MFC refuses a parameter of the proxy command.
    #[error("the MFC refuses the MFC proxy command: {0}")]
    ProxyParameter(#[source] MfcCommandError),
    /// The effective address of the proxy command gets no page.
    #[error("the MFC proxy command has no main storage: {0}")]
    ProxyTranslation(#[source] MfcTranslationError),
    /// The proxy command reads the byte at this address of the local store.
    /// Nothing wrote the byte, and no source gives it.
    #[error("the MFC proxy command reads the local store at 0x{0:05x}, which nothing wrote")]
    ProxyLocalStore(u32),
    /// CellGov does not run the proxy command for this reason.
    #[error("the MFC proxy command, because {0}")]
    ProxyUnmodelled(&'static str),
    /// The access reaches a byte of the local store past the limit in
    /// `SPU_LSLR`. No source says which byte the access gets.
    #[error("an access to the local store past the limit in SPU_LSLR")]
    PastStorageLimit,
    /// `SPU_LSLR` cannot hold this limit.
    #[error("0x{0:x} is no local storage limit of the SPU")]
    StorageLimitValue(u32),
    /// A store reaches `SPU_LSLR` while the SPU runs, or while its MFC holds
    /// a command.
    #[error(
        "the local storage limit takes no store while the SPU runs or its MFC holds a command"
    )]
    StorageLimitInUse,
    /// The access reaches an implementation-dependent register, in the part
    /// of the area with this name.
    #[error("the bits of the implementation-dependent registers {0}")]
    ImplementationRegister(&'static str),
    /// The SPU reached an instruction that the model does not run, so the
    /// area holds no state that a console could show. A run that stops at
    /// the fault of the SPU does not reach this refusal.
    #[error("the instruction at which the SPU stopped")]
    SpuFaulted,
    /// The access takes a reservation or depends on one.
    #[error("a reservation on an SPU's area")]
    Reservation,
}

impl SpuAreaRefusal {
    /// The part of the SPU that CellGov does not model.
    pub const fn gap(&self) -> Gap {
        const fn spu(thing: &'static str) -> Gap {
            Gap::not_modelled(System::Spu, thing)
        }
        const LOAD: Gap = spu("a load from an SPU register");
        const STORE: Gap = spu("a store to an SPU register");
        const PROXY: Gap = spu("an MFC proxy command");
        match self {
            Self::UnwrittenLocalStore => spu("the value of a local store byte that nothing wrote"),
            Self::UnknownBits(_) => LOAD.when("it keeps bits of unknown value"),
            Self::EmptyMailbox => LOAD.when("the outbound mailbox holds no message"),
            Self::PartialRegister => spu("an access to an SPU register")
                .when("it is not one access of the whole register"),
            Self::ReadOnly => STORE.when("the register is read-only"),
            Self::StoreBits(_) => STORE.when("it sets bits that the model does not take"),
            Self::RunRequest(_) => spu("a change of the isolated state of an SPU"),
            Self::UnmodelledChannel(_) => spu("an SPU channel behind the channel registers"),
            Self::ChannelStore { .. } => spu("the state of an SPU channel that a store sets"),
            Self::SlbClass => {
                spu("an SLB invalidate").when("it names an entry's segment and another class")
            }
            Self::ProxySequence => PROXY.when("its parameters come in another sequence"),
            Self::ProxyOpcode(_) => PROXY.when("it is no get and no put"),
            Self::ProxyParameter(_) => PROXY.when("the MFC refuses a parameter"),
            Self::ProxyTranslation(error) => error.gap(),
            Self::ProxyLocalStore(_) => {
                PROXY.when("it reads a local store byte that nothing wrote")
            }
            Self::ProxyUnmodelled(reason) => PROXY.when(reason),
            Self::PastStorageLimit => {
                spu("an access to the local store").when("it is past the limit in SPU_LSLR")
            }
            Self::StorageLimitValue(_) => {
                spu("a store to SPU_LSLR").when("the register cannot hold the limit")
            }
            Self::StorageLimitInUse => {
                spu("a store to SPU_LSLR").when("the SPU runs or its MFC holds a command")
            }
            Self::ImplementationRegister(_) => spu("an implementation-dependent SPU register"),
            Self::SpuFaulted => spu("the instruction at which the SPU stopped"),
            Self::Reservation => spu("a reservation on an SPU's area"),
        }
    }
}

/// An access that the model of an SPU's area does not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefusedSpuAreaAccess {
    /// The address of the instruction that made the access, when the unit
    /// named it.
    pub pc: Option<u64>,
    /// The physical SPU, by the index that `enable_logical_spe` takes.
    pub spu: u64,
    /// The offset in the area of the first byte that the refusal is about.
    pub offset: u64,
    /// Why the model does not answer the access.
    pub refusal: SpuAreaRefusal,
}

/// The state of `MFC_CNTL`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct MfcControl {
    suspended: bool,
    /// The last store asked for a purge.
    purged: bool,
    decrementer_halted: bool,
}

impl MfcControl {
    /// Whether the command queues are in normal operation.
    ///
    /// [CBEA p:227 s:15.10] A suspended queue takes commands and runs none, and a queue in the purge state takes none.
    pub(super) fn queues_run(self) -> bool {
        !self.suspended && !self.purged
    }

    /// The state after a store of `value`.
    ///
    /// The model takes a suspend and a purge only while the queues are
    /// empty, so each completes at once. A command that faults stops the
    /// run, so R finds no command to restart.
    fn stored(self, value: u64) -> Self {
        Self {
            // [CBEA p:227 s:15.10] A store with Sm set leaves Sc as it was.
            suspended: if value & MFC_CNTL_SM == 0 {
                value & MFC_CNTL_SC != 0
            } else {
                self.suspended
            },
            purged: value & MFC_CNTL_PC != 0,
            decrementer_halted: value & MFC_CNTL_DH != 0,
        }
    }

    /// The register's word and the bits of it that a source gives. `empty`
    /// says that the command queues hold no command.
    fn load(self, empty: bool) -> (u64, u64) {
        let mut word = if empty { MFC_CNTL_Q } else { 0 };
        let mut known = MFC_CNTL_Q | MFC_CNTL_SS;
        if self.suspended {
            word |= MFC_CNTL_SS;
        }
        // No source says what Ps gives after a store that asks for no purge.
        if self.purged {
            word |= MFC_CNTL_PS;
            known |= MFC_CNTL_PS;
        }
        (word, known)
    }
}

/// The byte ranges of a local store that stores wrote, as start and end.
/// No two ranges touch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct WrittenBytes(BTreeMap<u64, u64>);

impl WrittenBytes {
    pub(super) fn insert(&mut self, start: u64, end: u64) {
        let (mut lo, mut hi) = (start, end);
        while let Some((&at, &stop)) = self.0.range(..=hi).next_back() {
            if stop < lo {
                break;
            }
            self.0.remove(&at);
            (lo, hi) = (lo.min(at), hi.max(stop));
        }
        self.0.insert(lo, hi);
    }

    /// The first byte of `[start, end)` that no store wrote.
    pub(super) fn first_unwritten(&self, start: u64, end: u64) -> Option<u64> {
        let covered = self
            .0
            .range(..=start)
            .next_back()
            .map_or(start, |(_, &stop)| stop.max(start));
        (covered < end).then_some(covered)
    }
}

impl SpuArea {
    /// Whether [`Runtime::record_spus_taken_back`] saw a logical SPE hold the
    /// SPU.
    pub(super) fn was_held(&self) -> bool {
        self.held
    }
}

/// One SPU's area.
#[derive(Debug, Clone)]
pub(super) struct SpuArea {
    pub(super) at: SpuAreaBases,
    pub(super) unit: UnitId,
    /// The page table search for the addresses of the MFC. It is the same
    /// function for each run, so the state hash leaves it out.
    pub(super) translate: MfcTranslator,
    pub(super) slb: MfcSlb,
    pub(super) interrupts: InterruptStatus,
    /// The word of `MFC_DSISR`. lv1's reset leaves 0
    /// [OFW-4.93 lv1 a:0x3AFA44].
    pub(super) mfc_dsisr: u64,
    /// The word of `MFC_DAR`, or `None` before the first command.
    ///
    /// [CBE-Handbook p:114 s:4.3.5.3] The MFC stores the effective address of each DMA command in MFC_DAR during translation.
    pub(super) mfc_dar: Option<u64>,
    pub(super) proxy: ProxyCommands,
    pub(super) written: WrittenBytes,
    pub(super) mfc: MfcControl,
    pub(super) control: ControlState,
    /// The mode bits of `SPU_Cfg`.
    config: u64,
    pub(super) channels: ChannelAccess,
    /// The last message that a load took from `SPU_Out_Intr_Mbox`. `None`
    /// before the first one, and after a channel store dropped a later
    /// message.
    pub(super) taken_intr_message: Option<u32>,
    /// A logical SPE held the SPU when
    /// [`Runtime::record_spus_taken_back`] last ran.
    held: bool,
    /// The kernel started the SPU, with a store or with a proxy command.
    pub(super) started: bool,
}

impl LaneValue for SpuArea {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.at.area);
        lanes.lane(1, 1, self.at.privilege_1);
        lanes.lane(2, 0, self.unit.raw());
        let flags = [
            self.mfc.suspended,
            self.mfc.purged,
            self.mfc.decrementer_halted,
            self.held,
        ];
        for (slot, flag) in (0..).zip(flags) {
            lanes.lane(3, slot, u64::from(flag));
        }
        lanes.lane(4, 0, self.config);
        for (slot, (&start, &end)) in (0..).zip(&self.written.0) {
            lanes.lane(5, slot, start << 32 | end);
        }
        for (class, status) in (0..).zip(self.interrupts.0) {
            lanes.lane(6, class, status);
        }
        lanes.lane(7, 0, u64::from(self.channels.index));
        lanes.lane(7, 1, u64::from(self.channels.past_oldest));
        lanes.lane(8, 0, self.mfc_dsisr);
        lanes.lane(9, 0, u64::from(self.slb.index));
        for (slot, entry) in (0..).zip(self.slb.entries) {
            lanes.lane(10, slot, entry.esid);
            lanes.lane(11, slot, entry.vsid);
        }
        let parameters = match self.proxy.sequence {
            ProxySequence::Empty => [0; 4],
            ProxySequence::LocalStore { lsa } => [1, u64::from(lsa), 0, 0],
            ProxySequence::Address { lsa, ea } => [2, u64::from(lsa), ea, 0],
            ProxySequence::Command { lsa, ea, command } => [3, u64::from(lsa), ea, command],
            ProxySequence::AddressHigh { lsa, eah } => [4, u64::from(lsa), u64::from(eah), 0],
            ProxySequence::SizeAndTag { lsa, ea, size_tag } => {
                [5, u64::from(lsa), ea, u64::from(size_tag)]
            }
        };
        for (slot, word) in (0..).zip(parameters) {
            lanes.lane(12, slot, word);
        }
        lanes.lane(13, 0, u64::from(self.proxy.query_mask));
        lanes.lane(14, 0, u64::from(self.started));
        if let Some(ea) = self.mfc_dar {
            lanes.lane(15, 0, 1);
            lanes.lane(15, 1, ea);
        }
        lanes.lane(17, 0, self.control.privileged);
        if let Some(end) = self.control.sync {
            lanes.lane(18, 0, 1);
            lanes.lane(18, 1, end);
        }
        if let Some(message) = self.taken_intr_message {
            lanes.lane(19, 0, 1);
            lanes.lane(19, 1, u64::from(message));
        }
    }
}

/// The areas of a run, by physical SPU index, and the first stop at the MFC
/// of one of the SPUs.
///
/// The state hash leaves the stop out: no step follows it.
#[derive(Debug, Clone, Default)]
pub(super) struct SpuAreas(
    pub(super) BTreeMap<u64, SpuArea>,
    pub(super) Option<RefusedSpuMfc>,
);

impl SpuAreas {
    /// The sync-state terms of the areas, with the marks that each unit
    /// behind an area keeps for its channels. A run with no area adds none.
    pub(super) fn sync_term(&self, units: &UnitRegistry) -> u128 {
        self.0.iter().fold(0u128, |sum, (&spu, area)| {
            let marks = units.get(area.unit).map(|unit| unit.unsourced_channels());
            let marks =
                lanes::value_term(source::SPU_CHANNEL_SOURCE, spu, &marks.unwrap_or_default());
            let area = lanes::value_term(source::SPU_AREA, spu, area);
            sum.wrapping_add(area).wrapping_add(marks)
        })
    }

    /// The area that holds `addr`, with its SPU and the offset of `addr`.
    pub(super) fn at(&self, addr: u64) -> Option<(u64, &SpuArea, u64)> {
        self.0.iter().find_map(|(&spu, area)| {
            let offset = addr.checked_sub(area.at.area)?;
            (offset < LOGICAL_SPE_AREA_SIZE).then_some((spu, area, offset))
        })
    }
}

/// Each word that is half of a row of [`REGISTERS`] and that one 32-bit
/// access reaches. The windows of the area hold the row and not its words.
const PROXY_WORDS: [(Register, u64, u64); 4] = [
    proxy_register(ProxyRegister::EffectiveAddressHigh, MFC_EA_OFFSET, 4),
    proxy_register(ProxyRegister::EffectiveAddressLow, MFC_EAL_OFFSET, 4),
    proxy_register(ProxyRegister::SizeAndTag, MFC_PROXY_COMMAND_OFFSET, 4),
    proxy_register(ProxyRegister::CommandStatus, MFC_CMD_STATUS_OFFSET, 4),
];

/// The register that `[offset, offset + len)` reaches and nothing else, or
/// the refusal of the access.
fn whole_register(offset: u64, len: u64) -> Result<Register, SpuAreaRefusal> {
    REGISTERS
        .iter()
        .chain(&PROXY_WORDS)
        .find(|&&(_, at, size)| (at, size) == (offset, len))
        .map(|&(register, ..)| register)
        .ok_or(SpuAreaRefusal::PartialRegister)
}

/// The big-endian number in the 4 or 8 `bytes` of a register.
pub(super) fn word_of(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0, |word, &byte| word << 8 | u64::from(byte))
}

/// The bit of `SPU_Cfg` that puts `register` in OR mode.
///
/// [CBEA p:239 s:16.4] SPU_Cfg bit 63 sets signal notification 1's mode, and bit 62 sets 2's.
const fn signal_mode_bit(register: SignalNotifier) -> u64 {
    match register {
        SignalNotifier::One => 1,
        SignalNotifier::Two => 2,
    }
}

/// Whether the model takes a store of `value` to `register`.
fn check_store(register: Register, value: u64) -> Result<(), SpuAreaRefusal> {
    let taken = match register {
        Register::Status
        | Register::MboxStat
        | Register::OutMbox(_)
        | Register::Proxy(ProxyRegister::QueueStatus | ProxyRegister::TagStatus) => {
            return Err(SpuAreaRefusal::ReadOnly)
        }
        // [CBEA p:89 s:8.4.1] A store of 0 requests no query.
        // Each other value asks for a query or is reserved. A model that takes
        // a query must set T of the class 2 interrupt status when the
        // condition is met [CBEA p:268 s:21.5.3]. The condition is a level,
        // so it sets T again after a clear [CBEA p:269 s:21.5.3].
        Register::Proxy(ProxyRegister::QueryType) => 0,
        Register::Proxy(ProxyRegister::LocalStoreAddress) => LS_SIZE - 1,
        Register::Proxy(
            ProxyRegister::EffectiveAddress
            | ProxyRegister::EffectiveAddressHigh
            | ProxyRegister::EffectiveAddressLow
            | ProxyRegister::Command
            | ProxyRegister::SizeAndTag
            | ProxyRegister::CommandStatus
            | ProxyRegister::QueryMask,
        ) => u64::MAX,
        // [CBEA p:92 s:8.5.1] Bits 30:31 are the request: 00 stops the SPU, 01 starts it, and the other values change its isolated state.
        Register::RunCntl if value & 0b10 != 0 => {
            return Err(SpuAreaRefusal::RunRequest(value as u32));
        }
        Register::RunCntl => u64::from(SPU_RUN_CNTL_RUN_REQUEST),
        Register::InMbox | Register::Signal(_) => u64::MAX,
        Register::Npc => NPC_BITS,
        Register::Slb(register) => register.store_bits(),
        Register::MfcControl => MFC_CNTL_STORE_BITS,
        Register::Control(register) => register.store_bits(),
        Register::ChannelIndex => CHANNEL_NUMBER_BITS,
        // The caller checks the word against the selected channel.
        Register::Channel(_) => u64::MAX,
        Register::Config => SPU_CFG_SIGNAL_MODE_BITS,
    };
    match value & !taken {
        0 => Ok(()),
        bits => Err(SpuAreaRefusal::StoreBits(bits)),
    }
}

impl Runtime {
    /// Stop the new SPU `unit`, and put it behind the area of physical SPU
    /// `spu` at the real addresses `at`.
    ///
    /// The area starts in the state that lv1's boot reset leaves. `translate`
    /// gives the pages of the MFC's effective addresses.
    ///
    /// # Errors
    ///
    /// Returns a [`SpuAreaError`]. The runtime then keeps the windows that
    /// it mapped before the refusal, so the caller drops the runtime.
    pub fn open_spu_area(
        &mut self,
        spu: u64,
        at: SpuAreaBases,
        unit: UnitId,
        translate: MfcTranslator,
    ) -> Result<(), SpuAreaError> {
        if self.spu_areas.0.contains_key(&spu) {
            return Err(SpuAreaError::Opened { spu });
        }
        self.request_unit_stop(unit)
            .map_err(|source| SpuAreaError::Unit { spu, source })?;
        if let Some(target) = self.registry.get_mut(unit) {
            target.enter_spu_area();
            target
                .connect_out_intr_mbox()
                .map_err(|source| SpuAreaError::Unit { spu, source })?;
        }
        for (offset, len) in SPU_AREA_WINDOWS {
            self.memory
                .map_window(at.area.saturating_add(offset), len as usize, SPU_AREA_LABEL)
                .map_err(|source| SpuAreaError::Window { spu, source })?;
        }
        self.map_spu_privilege_1(at.privilege_1)
            .map_err(|source| SpuAreaError::Window { spu, source })?;
        if !self
            .mailbox_registry
            .register_at(MailboxId::new(unit.raw()), SPU_IN_MBOX_DEPTH as usize)
        {
            return Err(SpuAreaError::MailboxTaken { spu });
        }
        let area = SpuArea {
            at,
            unit,
            translate,
            slb: MfcSlb::default(),
            interrupts: InterruptStatus::default(),
            mfc_dsisr: 0,
            mfc_dar: None,
            proxy: ProxyCommands::default(),
            written: WrittenBytes::default(),
            mfc: MfcControl::default(),
            control: ControlState::default(),
            config: 0,
            channels: ChannelAccess::default(),
            taken_intr_message: None,
            held: false,
            started: false,
        };
        self.spu_areas.0.insert(spu, area);
        self.project_spu_area(spu);
        Ok(())
    }

    /// The first access of the uncommitted `step` that the model of an
    /// SPU's area does not answer, or `None`.
    ///
    /// The caller stops the run at such an access and does not commit the
    /// step. A step that faulted commits no access, so it has none.
    pub fn refused_spu_area_access(&self, step: &RuntimeStep) -> Option<RefusedSpuAreaAccess> {
        if self.spu_areas.0.is_empty() || step.result.fault.is_some() {
            return None;
        }
        let pc = step.result.local_diagnostics.pc;
        step.effects.iter().find_map(|effect| {
            let (range, store, reserves) = match effect {
                Effect::SharedReadIntent { range, .. } => (*range, None, false),
                Effect::SharedWriteIntent { range, bytes, .. } => {
                    (*range, Some(bytes.bytes()), false)
                }
                Effect::ConditionalStore { range, .. } => (*range, None, true),
                Effect::ReservationAcquire { line_addr, .. } => {
                    (ByteRange::new(GuestAddr::new(*line_addr), 1)?, None, true)
                }
                _ => return None,
            };
            let (spu, area, offset) = self.spu_areas.at(range.start().raw())?;
            let (offset, refusal) = if reserves {
                (offset, SpuAreaRefusal::Reservation)
            } else {
                self.check_spu_area_access(spu, area, (offset, range.length()), store, pc)
                    .err()?
            };
            Some(RefusedSpuAreaAccess {
                pc,
                spu,
                offset,
                refusal,
            })
        })
    }

    /// Whether the model answers the access at `(offset, len)` of `area`:
    /// a store of the bytes in `store`, or a load.
    ///
    /// # Errors
    ///
    /// The refusal, with the offset of the first byte that it is about.
    fn check_spu_area_access(
        &self,
        spu: u64,
        area: &SpuArea,
        (offset, len): (u64, u64),
        store: Option<&[u8]>,
        pc: Option<u64>,
    ) -> Result<(), (u64, SpuAreaRefusal)> {
        if self.registry.effective_status(area.unit) == Some(UnitStatus::Faulted) {
            return Err((offset, SpuAreaRefusal::SpuFaulted));
        }
        if offset < LS_SIZE {
            return self.check_spu_storage_access(area, (offset, len), store.is_some());
        }
        let register = whole_register(offset, len).map_err(|refusal| (offset, refusal))?;
        if let Register::Channel(half) = register {
            self.check_spu_channel(area, half, store.map(word_of))
                .map_err(|refusal| (offset, refusal))?;
        }
        if let Some(bytes) = store {
            return self
                .check_spu_register_store(area, register, word_of(bytes))
                .map_err(|refusal| (offset, refusal));
        }
        if register == Register::Proxy(ProxyRegister::CommandStatus) {
            self.next_spu_proxy_transfer(spu, area)
                .map_err(|refusal| (offset, refusal))?;
        }
        if let Register::OutMbox(mailbox) = register {
            return match self.spu_outbound_word(area, mailbox) {
                Some(_) => Ok(()),
                None => Err((offset, SpuAreaRefusal::EmptyMailbox)),
            };
        }
        let firmware = self.hypervisor.firmware().unwrap_or_default();
        let kept = pc.map_or(u64::MAX, |pc| kept_bits(firmware, pc)) & (u64::MAX >> (64 - 8 * len));
        let known = self.spu_area_word(area, register).map_or(0, |(_, k)| k);
        match kept & !known {
            0 => Ok(()),
            bits => Err((offset, SpuAreaRefusal::UnknownBits(bits))),
        }
    }

    /// Whether the model answers the access at `(offset, len)`, which starts
    /// in the local store of `area`: a store, or a load. The refusal is as
    /// for [`Self::check_spu_area_access`].
    fn check_spu_storage_access(
        &self,
        area: &SpuArea,
        (offset, len): (u64, u64),
        store: bool,
    ) -> Result<(), (u64, SpuAreaRefusal)> {
        let end = self.spu_storage_end(area.unit);
        if offset + len > end {
            // The byte after the whole local store is in MFC_MSSync.
            let refusal = if end < LS_SIZE {
                SpuAreaRefusal::PastStorageLimit
            } else {
                SpuAreaRefusal::PartialRegister
            };
            return Err((offset.max(end), refusal));
        }
        if store {
            return Ok(());
        }
        match area.written.first_unwritten(offset, offset + len) {
            Some(byte) => Err((byte, SpuAreaRefusal::UnwrittenLocalStore)),
            None => Ok(()),
        }
    }

    /// Whether the model takes a store of `value` to `register` of `area`.
    fn check_spu_register_store(
        &self,
        area: &SpuArea,
        register: Register,
        value: u64,
    ) -> Result<(), SpuAreaRefusal> {
        if let Register::Slb(register) = register {
            area.slb.check_store(register, value)?;
        }
        if let Register::Control(register) = register {
            self.check_spu_control_store(area, register, value)?;
        }
        // The model does not suspend or purge a queue that holds a
        // command.
        // [CBEA p:227 s:15.10] A store with Sm set ignores Sc.
        let stopping = match value & MFC_CNTL_SM {
            0 => value & (MFC_CNTL_SC | MFC_CNTL_PC),
            _ => value & MFC_CNTL_PC,
        };
        if register == Register::MfcControl && stopping != 0 && !self.mfc_queue_empty(area) {
            return Err(SpuAreaRefusal::StoreBits(stopping));
        }
        check_store(register, value)
    }

    /// Whether the MFC of `area` has no command in its two queues.
    ///
    /// [CBEA p:229 s:15.10] Q of MFC_CNTL is 1 when both MFC command queues are empty.
    pub(super) fn mfc_queue_empty(&self, area: &SpuArea) -> bool {
        let holds_list = self
            .registry
            .get(area.unit)
            .is_some_and(|unit| unit.holds_list());
        self.dma_queue.issuer_idle(area.unit) && !holds_list
    }

    /// Whether an enabled logical SPE holds the physical SPU `spu`.
    fn spu_is_held(&self, spu: u64) -> bool {
        let spes = self.hypervisor.groups().spe().enabled().enabled();
        spes.values().any(|spe| spe.spu == spu)
    }

    /// The word that a load of `register` gives and the bits of it that a
    /// source gives, or `None` for a register whose loads no source gives.
    ///
    /// [CBEA p:100 s:8.6.3] SPU_Mbox_Stat holds the outbound interrupt messages in bits 8:15, the free inbound entries in bits 16:23 and the outbound messages in bits 24:31.
    /// [CBEA p:231 s:15.12] SPU_Out_Intr_Mbox holds its message in bits 32:63, and its other bits are 0.
    fn spu_area_word(&self, area: &SpuArea, register: Register) -> Option<(u64, u64)> {
        let unit = area.unit;
        if self.held_inputs.hides_spu_stop(unit) {
            match register {
                // On the console, the stop code reads 0 while the SPU runs.
                // Facts: `hw.spu.stop.code_while_running`.
                Register::Status => return Some((u64::from(SPU_STATUS_R), u64::MAX)),
                Register::Npc => return None,
                _ => {}
            }
        }
        Some(match register {
            Register::InMbox | Register::RunCntl | Register::Signal(_) => return None,
            // lv1's reset waits for R = 0, and no source gives the other bits
            // after it. The first start gives them.
            // [CBEA p:93 s:8.5.2] The stop code is not valid while P is 0.
            // The console gives 0 there while the SPU runs, and after a stop
            // request, a halt or an invalid instruction. The captures are
            // `spu_raw_status_restart` and, for the halt, `spu_raw_status_halt`.
            // Facts: `hw.spu.stop.code_while_running`,
            // `hw.spu.stop.code_without_p`.
            Register::Status => {
                let status = self.unit_spu_status(unit)?;
                let known = match area.started {
                    false => u64::from(SPU_STATUS_R),
                    true => u64::MAX,
                };
                (u64::from(status) & known, known)
            }
            // [CBEA p:95 s:8.5.3] The register is undefined while the SPU runs.
            Register::Npc => (u64::from(self.unit_stop_registers(unit)?.npc), u64::MAX),
            Register::OutMbox(mailbox) => match self.spu_outbound_word(area, mailbox) {
                Some(word) => (u64::from(word), u64::MAX),
                None => (0, 0),
            },
            Register::MboxStat => {
                let queued = self.mailbox_registry.get(MailboxId::new(unit.raw()))?.len();
                let free = SPU_IN_MBOX_DEPTH.saturating_sub(queued as u32);
                let count = |mailbox| u64::from(self.spu_outbound_message(unit, mailbox).is_some());
                let word = count(OutboundMailbox::Interrupt) << 16
                    | u64::from(free) << 8
                    | count(OutboundMailbox::Message);
                (word, u64::MAX)
            }
            Register::Slb(register) => (area.slb.load(register)?, u64::MAX),
            Register::Proxy(register) => self.spu_proxy_word(area, register),
            Register::MfcControl => area.mfc.load(self.mfc_queue_empty(area)),
            Register::Control(register) => self.spu_control_word(area, register)?,
            Register::ChannelIndex => (u64::from(area.channels.index), u64::MAX),
            Register::Channel(half) => self.load_spu_channel(area, half),
            Register::Config => (area.config, SPU_CFG_READ_BITS),
        })
    }

    /// Whether the batch `effects` from `space` stores to an area, or takes a
    /// message of an outbound mailbox with a load.
    ///
    /// Such a load can wake the SPU as a store can, so the events due by the
    /// commit come before both.
    pub(super) fn stores_to_spu_area(&self, space: AddressSpaceId, effects: &[Effect]) -> bool {
        !self.spu_areas.0.is_empty()
            && space == AddressSpaceId::BOOT
            && effects.iter().any(|effect| match effect {
                Effect::SharedWriteIntent { range, .. } => {
                    self.spu_areas.at(range.start().raw()).is_some()
                }
                Effect::SharedReadIntent { range, .. } => {
                    let reached = self.spu_areas.at(range.start().raw());
                    reached.is_some_and(|(_, _, offset)| {
                        let register = whole_register(offset, range.length());
                        matches!(register, Ok(Register::OutMbox(_)))
                    })
                }
                _ => false,
            })
    }

    /// Give each store of the committed batch that reaches an area to its
    /// SPU, and record which SPUs lv1 took back. Also act on each load that
    /// changes the SPU; see [`Self::note_spu_area_load`].
    ///
    /// The caller checked the batch with
    /// [`Self::refused_spu_area_access`]. The runtime logs a refused store
    /// that gets here as a broken invariant.
    pub(super) fn route_spu_area_stores(&mut self, space: AddressSpaceId, effects: &[Effect]) {
        if self.spu_areas.0.is_empty() || space != AddressSpaceId::BOOT {
            return;
        }
        self.record_spus_taken_back();
        for effect in effects {
            let (range, store) = match effect {
                Effect::SharedReadIntent { range, .. } => (range, None),
                Effect::SharedWriteIntent { range, bytes, .. } => (range, Some(bytes)),
                _ => continue,
            };
            let Some((spu, area, offset)) = self.spu_areas.at(range.start().raw()) else {
                continue;
            };
            let Some(bytes) = store else {
                self.note_spu_area_load(spu, offset, range.length());
                continue;
            };
            let bytes = bytes.bytes();
            let extent = (offset, range.length());
            let landed = self
                .check_spu_area_access(spu, area, extent, Some(bytes), None)
                .map_err(|(_, refusal)| refusal.to_string())
                .and_then(|()| {
                    self.land_spu_area_store(spu, offset, bytes)
                        .map_err(|err| err.to_string())
                });
            if let Err(why) = landed {
                self.lv2_host.log_invariant_break(
                    "runtime.spu_area_store_refused",
                    format_args!("physical SPU {spu} refused a store at 0x{offset:x}: {why}"),
                );
            }
        }
    }

    /// Acts on a committed load of `len` bytes at `offset` of the area of
    /// `spu`. These loads change the SPU:
    /// - a load of the inbound mailbox's data port moves the port;
    /// - a load of an outbound mailbox takes the message;
    /// - a load of `MFC_CMDStatus` queues the proxy command.
    fn note_spu_area_load(&mut self, spu: u64, offset: u64, len: u64) {
        match whole_register(offset, len) {
            Ok(Register::Channel(ChannelHalf::Data)) => self.note_spu_channel_data_load(spu),
            // The load came before the kept step that wrote the message.
            Ok(Register::OutMbox(mailbox)) if self.hides_spu_message(spu, mailbox) => {}
            Ok(Register::OutMbox(mailbox)) => self.take_spu_outbound_message(spu, mailbox),
            Ok(Register::Proxy(ProxyRegister::CommandStatus)) => self.queue_spu_proxy_command(spu),
            _ => {}
        }
    }

    /// Records which SPUs a logical SPE holds. Resets each SPU that lv1 took
    /// back, and the SLB of each SPU that lv1 enabled an SPE on.
    ///
    /// The commit of the hypercall calls this, so no access comes between
    /// the hypercall and the reset.
    ///
    /// Facts: `hw.spu.area_enable.slb_reset`,
    /// `hw.spu.area_reset.take_back_caller`.
    pub(super) fn record_spus_taken_back(&mut self) {
        let spus: Vec<u64> = self.spu_areas.0.keys().copied().collect();
        for spu in spus {
            let holds = self.spu_is_held(spu);
            let Some(area) = self.spu_areas.0.get_mut(&spu) else {
                continue;
            };
            match (std::mem::replace(&mut area.held, holds), holds) {
                (false, true) => {
                    area.slb = MfcSlb::default();
                    self.project_spu_area(spu);
                }
                (true, false) => self.reset_spu_area(spu),
                _ => {}
            }
        }
    }

    /// Land the store of `bytes` at `offset` of the area of `spu`: a checked
    /// store of the kernel, or a store of lv1's reset.
    pub(super) fn land_spu_area_store(
        &mut self,
        spu: u64,
        offset: u64,
        bytes: &[u8],
    ) -> Result<(), ProblemStateError> {
        let Some(unit) = self.spu_areas.0.get(&spu).map(|area| area.unit) else {
            return Err(ProblemStateError::UnknownUnit);
        };
        if offset < LS_SIZE {
            return self.land_spu_local_store(spu, unit, offset, bytes);
        }
        self.note_problem_state_access(unit);
        // An event that occurred before the store is not an effect of it.
        self.registry.sync_clocks(self.time);
        self.refresh_spu_channels(spu, self.time);
        let value = word_of(bytes);
        match whole_register(offset, bytes.len() as u64) {
            Ok(Register::InMbox) => {
                self.write_unit_in_mbox(unit, value as u32)?;
                self.held_inputs.note_inbound_message(unit, self.time);
                self.refresh_spu_channels(spu, self.time);
            }
            Ok(Register::RunCntl) if value == u64::from(SPU_RUN_CNTL_RUN_REQUEST) => {
                self.start_spu(spu)?
            }
            Ok(Register::RunCntl) => self.stop_spu(spu, unit)?,
            // [CBEA p:95 s:8.5.3] A store while the SPU runs is ignored.
            Ok(Register::Npc) if self.held_inputs.spu_stops_after(unit, self.time) => {}
            Ok(Register::Npc) => match self.write_unit_npc(unit, value as u32) {
                Err(ProblemStateError::Running) => {}
                landed => landed?,
            },
            Ok(Register::Signal(register)) => {
                self.write_unit_signal(unit, register, value as u32)?;
                self.refresh_spu_channels(spu, self.time);
            }
            Ok(Register::Control(register)) => self.land_spu_control_store(spu, register, value)?,
            Ok(Register::ChannelIndex) => {
                if let Some(area) = self.spu_areas.0.get_mut(&spu) {
                    area.channels.select(value as u8);
                }
            }
            Ok(Register::Channel(half)) => self.land_spu_channel_store(spu, half, value as u32)?,
            Ok(Register::Slb(register)) => {
                if let Some(area) = self.spu_areas.0.get_mut(&spu) {
                    area.slb.store(register, value);
                }
            }
            Ok(Register::Proxy(register)) => {
                if let Some(area) = self.spu_areas.0.get_mut(&spu) {
                    area.proxy.store(register, value);
                }
            }
            Ok(Register::MfcControl) => {
                if let Some(area) = self.spu_areas.0.get_mut(&spu) {
                    area.mfc = area.mfc.stored(value);
                }
                let halted = value & MFC_CNTL_DH != 0;
                let target = self.registry.unit_mut(unit)?;
                let deadline = target.event_deadline();
                target.halt_decrementer(halted, self.time);
                // The count of a wait for Tm stops here, so its deadline
                // ends the wait only if the count passed 0 before the halt.
                // [CBEA p:227 s:15.10] Dh keeps the decrementer halted until Dh is reset and the SPU writes SPU_WrDec.
                if halted && deadline.is_some_and(|at| at > self.time) {
                    self.timer_wakes.cancel_unit_event(unit);
                }
            }
            Ok(Register::Config) => {
                let target = self.registry.unit_mut(unit)?;
                for register in [SignalNotifier::One, SignalNotifier::Two] {
                    let logical_or = value & signal_mode_bit(register) != 0;
                    target.set_signal_logical_or(register, logical_or)?;
                }
                if let Some(area) = self.spu_areas.0.get_mut(&spu) {
                    area.config = value;
                }
            }
            Ok(Register::Status | Register::MboxStat | Register::OutMbox(_)) | Err(_) => {}
        }
        self.project_spu_area(spu);
        Ok(())
    }

    /// Land the store of `bytes` in the local store of `unit`, and record
    /// the bytes of the area of `spu` as written.
    fn land_spu_local_store(
        &mut self,
        spu: u64,
        unit: UnitId,
        offset: u64,
        bytes: &[u8],
    ) -> Result<(), ProblemStateError> {
        self.registry
            .unit_mut(unit)?
            .land_local_store(offset as u32, bytes)?;
        if let Some(area) = self.spu_areas.0.get_mut(&spu) {
            area.written.insert(offset, offset + bytes.len() as u64);
        }
        let reached = ByteRange::contiguous_u32(offset as u32, bytes.len() as u32);
        self.observations
            .problem_state_accesses
            .push((unit, reached));
        Ok(())
    }

    /// Rewrites the windows of each SPU among `units`. A command of either
    /// MFC queue changes `MFC_CNTL` when it completes.
    pub(super) fn project_spu_areas_of(&mut self, units: impl Iterator<Item = UnitId> + Clone) {
        let areas = self.spu_areas.0.iter();
        let spus: Vec<u64> = areas
            .filter(|(_, area)| units.clone().any(|unit| unit == area.unit))
            .map(|(&spu, _)| spu)
            .collect();
        for spu in spus {
            self.project_spu_area(spu);
        }
    }

    /// Rewrite the registers that the windows of `spu` show. A bit that no
    /// source gives shows 0.
    pub(super) fn project_spu_area(&mut self, spu: u64) {
        self.map_shown_mfc_dar(spu);
        let privilege_1 = self.sample_spu_privilege_1(spu);
        let Some(area) = self.spu_areas.0.get(&spu) else {
            return;
        };
        let mut words: Vec<(u64, u64, u64)> = REGISTERS
            .iter()
            .filter_map(|&(register, offset, size)| {
                let (word, _) = self.spu_area_word(area, register)?;
                Some((area.at.area + offset, size, word))
            })
            .collect();
        words.extend(privilege_1.into_iter().map(|(at, word)| (at, 8, word)));
        for (at, size, word) in words {
            let bytes = &word.to_be_bytes()[8 - size as usize..];
            let Some(range) = ByteRange::new(GuestAddr::new(at), size) else {
                continue;
            };
            if self.memory.read(range).is_some_and(|held| held == bytes) {
                continue;
            }
            self.host_write_spu_area(spu, HostWriter::SpuProblemState, range, bytes);
        }
    }

    /// Writes `bytes` at the real address `range` for the MFC or the
    /// registers of `spu`. The runtime logs a refusal as a broken invariant.
    pub(super) fn host_write_spu_area(
        &mut self,
        spu: u64,
        writer: HostWriter,
        range: ByteRange,
        bytes: &[u8],
    ) {
        if let Err(err) = self.host_write(writer, AddressSpaceId::BOOT, range, bytes, None) {
            self.lv2_host.log_invariant_break(
                "runtime.spu_area_projection_failed",
                format_args!(
                    "the memory refused the bytes of physical SPU {spu} at {range:?}: {err}"
                ),
            );
        }
    }
}

#[cfg(test)]
#[path = "tests/spu/spu_area_state_tests.rs"]
mod state_tests;

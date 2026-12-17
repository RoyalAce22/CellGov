//! The trace record type, the format version, and each record's tag, length and level.

use crate::hash::StateHash;
use crate::level::TraceLevel;
use cellgov_event::UnitId;
use cellgov_time::{Budget, Epoch, GuestTicks, InstructionCost};

use super::codec::{
    TAG_BARRIER, TAG_COMMIT_APPLIED, TAG_EFFECT_EMITTED, TAG_HOST_INVARIANT_BREAK, TAG_HOST_WRITE,
    TAG_HYPERCALL_ENTERED, TAG_HYPERCALL_RETURNED, TAG_HYPERVISOR_CONSOLE, TAG_INTERRUPT_DELIVERED,
    TAG_PPU_STATE_FULL, TAG_PPU_STATE_HASH, TAG_RESERVED_REGION_READ, TAG_RUN_IDENTITY,
    TAG_SPU_REGISTERS, TAG_SPU_STATE_FULL, TAG_SPU_STATE_HASH, TAG_STATE_HASH_CHECKPOINT,
    TAG_STATE_HASH_SCHEME, TAG_STEP_COMPLETED, TAG_SYSCALL_ENTERED, TAG_SYSCALL_RETURNED,
    TAG_UNIT_BLOCKED, TAG_UNIT_SCHEDULED, TAG_UNIT_STOPPED, TAG_UNIT_WOKEN,
    TAG_UNSYNCED_CODE_FETCH,
};
use super::reasons::{
    HashCheckpointKind, HostWriter, TracedBarrierKind, TracedBlockReason, TracedEffectKind,
    TracedHypercallDisposition, TracedInvariantBreakReason, TracedSyscallDisposition,
    TracedWakeReason, TracedYieldReason,
};

/// Version of the binary trace format, carried by the
/// [`TraceRecord::RunIdentity`] header record.
///
/// A stream whose first record is not `RunIdentity` is version 1 and
/// carries no run identity.
pub const TRACE_FORMAT_VERSION: u32 = 11;

/// The most console bytes one [`TraceRecord::HypervisorConsole`] record
/// carries: the bytes one logical console send holds in r5 to r8.
pub const CONSOLE_RECORD_BYTES: usize = 32;

/// [`TraceRecord::UnsyncedCodeFetch`] `sequence` bit: a `dcbst` on the
/// line ran after the store.
pub const SEQUENCE_DCBST: u8 = 1;
/// [`TraceRecord::UnsyncedCodeFetch`] `sequence` bit: a heavyweight
/// `sync` ran after the store.
pub const SEQUENCE_SYNC: u8 = 2;
/// [`TraceRecord::UnsyncedCodeFetch`] `sequence` bit: an `icbi` on the
/// line ran after the store.
pub const SEQUENCE_ICBI: u8 = 4;

/// A single structured trace record.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TraceRecord {
    /// Header record: the format version, then fingerprints of the run's
    /// identity triple and boot overrides.
    ///
    /// The header leads the stream and never repeats.
    RunIdentity {
        /// [`TRACE_FORMAT_VERSION`] at the time the stream was written.
        format_version: u32,
        /// Fingerprint of the firmware half; 0 when the run named no
        /// managed firmware.
        firmware: u64,
        /// Fingerprint of the game half; 0 when the run named no store
        /// entry.
        game: u64,
        /// Fingerprint of the boot overrides the run applied; 0 when it
        /// applied none.
        overrides: u64,
    },
    /// Scheduler selected a unit and granted it a budget.
    UnitScheduled {
        /// Unit that was scheduled.
        unit: UnitId,
        /// Budget granted to the unit for this step.
        granted_budget: Budget,
        /// Guest-time clock at scheduling.
        time: GuestTicks,
        /// Commit epoch at scheduling.
        epoch: Epoch,
    },
    /// A unit's `run_until_yield` returned.
    StepCompleted {
        /// Unit that completed the step.
        unit: UnitId,
        /// Reason the unit yielded.
        yield_reason: TracedYieldReason,
        /// Guest ticks the step cost.
        consumed_cost: InstructionCost,
        /// Guest-time clock after the step.
        time_after: GuestTicks,
    },
    /// Commit pipeline finished processing a step's effects.
    CommitApplied {
        /// Unit whose step was committed.
        unit: UnitId,
        /// Number of writes that landed in shared memory.
        writes_committed: u32,
        /// Number of effects deferred past this commit.
        effects_deferred: u32,
        /// Whether the step's effects were discarded due to a fault.
        fault_discarded: bool,
        /// Commit epoch after this commit.
        epoch_after: Epoch,
    },
    /// State hash captured at a controlled checkpoint.
    StateHashCheckpoint {
        /// Which subsystem the hash covers.
        kind: HashCheckpointKind,
        /// Hash value.
        hash: StateHash,
    },
    /// One record per effect, in emission order, with `sequence` running 0..N
    /// within the step. Effect payloads (write bytes, mailbox messages, DMA
    /// descriptors) are not included.
    EffectEmitted {
        /// Unit that emitted the effect.
        unit: UnitId,
        /// Per-step emission sequence number.
        sequence: u32,
        /// Effect variant.
        kind: TracedEffectKind,
    },
    /// Status overridden to `Blocked`. Emitted once per transition, after
    /// `CommitApplied`.
    UnitBlocked {
        /// Unit that transitioned to blocked.
        unit: UnitId,
        /// Why the unit blocked.
        reason: TracedBlockReason,
    },
    /// Status overridden to `Runnable` by the commit pipeline, a DMA
    /// completion, or a timer deadline. Emitted once per transition,
    /// after `CommitApplied`.
    UnitWoken {
        /// Unit that transitioned to runnable.
        unit: UnitId,
        /// Why the unit was woken.
        reason: TracedWakeReason,
    },
    /// Per-step PPU state fingerprint at instruction retire.
    ///
    /// `hash` covers every [`PpuStateFull`](Self::PpuStateFull) field but
    /// `step` and `pc`, under the scheme the stream's
    /// [`StateHashScheme`](Self::StateHashScheme) record names. The stream
    /// carries one per retired instruction while per-step tracing is
    /// active.
    PpuStateHash {
        /// Per-thread retired-instruction counter.
        step: u64,
        /// PC of the instruction that just retired.
        pc: u64,
        /// Hash of the PPU architectural state.
        hash: StateHash,
    },
    /// PPU register snapshot at instruction retire.
    ///
    /// Opt-in `[lo, hi]` window only, never on the hot path. Carries the
    /// full fingerprint input set of [`PpuStateHash`](Self::PpuStateHash)
    /// uncompressed, so a hash divergence always names the disagreeing
    /// field in the zoom diff. The supervisor registers appear only as
    /// their digest, so a divergence there names no single register.
    /// `step` matches `PpuStateHash::step` for the same instruction.
    PpuStateFull {
        /// Per-thread retired-instruction counter.
        step: u64,
        /// PC of the instruction that just retired.
        pc: u64,
        /// General-purpose registers r0..r31.
        gpr: [u64; 32],
        /// Link register.
        lr: u64,
        /// Count register.
        ctr: u64,
        /// Fixed-point exception register.
        xer: u64,
        /// Condition register.
        cr: u32,
        /// Active reservation's 128-byte line address, if held.
        reservation_line: Option<u64>,
        /// Floating-point status and control register.
        fpscr: u32,
        /// AltiVec VR-usage mask.
        vrsave: u32,
        /// Floating-point registers f0..f31 as raw bit patterns.
        fpr: [u64; 32],
        /// Vector registers v0..v31, byte 0 of each the most significant.
        vr: [u128; 32],
        /// Vector status and control register.
        vscr: u32,
        /// The supervisor registers' digest. For a thread with no supervisor
        /// registers, the MSR bits FP and VXU that the thread set by use.
        supervisor: u64,
    },
    /// Host-side invariant break observed during `Lv2Host::dispatch`.
    /// One record per `record_invariant_break` call in `cellgov_lv2`.
    HostInvariantBreak {
        /// Category of the break.
        reason: TracedInvariantBreakReason,
    },
    /// One record per syscall entry, emitted by the runtime before
    /// `Lv2Host::dispatch` runs (or, for the `TIMER_USLEEP` /
    /// `TIMER_SLEEP` fast-path, before guest-time advance).
    SyscallEntered {
        /// Requester unit id (the PPU that issued `sc`).
        unit: UnitId,
        /// Raw value the dispatcher saw at `result.syscall_args[0]`:
        /// LV2 syscall number, hypercall number, or the synthetic
        /// `UNRESOLVED_IMPORT` sentinel for HLE trampolines.
        num: u64,
        /// Argument registers GPR 3..=10 in declaration order.
        args: [u64; 8],
        /// Classified dispatch arm.
        disposition: TracedSyscallDisposition,
    },
    /// Reads of a reserved-zero-readable region (RSX / SPU ranges the
    /// runtime models as provisional zeros), one record per distinct
    /// `(addr, len)` drained after a step or commit. The zeros the
    /// guest saw were a modeling choice, so a replay comparison can
    /// find where that choice touched the run.
    ReservedRegionRead {
        /// Unit whose step (or commit) the reads are attributed to.
        unit: UnitId,
        /// Runtime step count at the drain.
        step: u64,
        /// Guest address of the first byte read.
        addr: u64,
        /// Bytes read.
        len: u32,
        /// Reads of exactly this `(addr, len)` since the previous drain.
        hits: u32,
    },
    /// The value a syscall handed back to its caller, emitted when the
    /// runtime stores it for the caller's next step: in the dispatching
    /// commit for an immediate return, at wake time for a call that
    /// blocked. Pairs with the caller's most recent
    /// [`SyscallEntered`](Self::SyscallEntered).
    SyscallReturned {
        /// Caller the value is delivered to.
        unit: UnitId,
        /// Value written to the caller's `r3`.
        code: u64,
        /// Guest-time clock when the value was delivered.
        time: GuestTicks,
    },
    /// A write the runtime itself landed in guest memory, one record
    /// per accepted write. A refused write emits nothing: it changed
    /// no guest-visible byte.
    HostWrite {
        /// Host mechanism that produced the write.
        writer: HostWriter,
        /// Address space the write landed in; 0 is the boot space.
        space: u32,
        /// Guest address of the first byte written.
        addr: u64,
        /// Bytes written.
        len: u32,
        /// Reservations the write's clear sweep dropped.
        reservations_cleared: u32,
    },
    /// The scheme ids of the stream's state hashes.
    ///
    /// A run writes it once, directly after the
    /// [`RunIdentity`](Self::RunIdentity) header. A stream without it
    /// holds hashes of the FNV-1a PPU scheme and of the first checkpoint
    /// scheme.
    StateHashScheme {
        /// Scheme id of every [`PpuStateHash`](Self::PpuStateHash) in the
        /// stream.
        ppu: u64,
        /// Scheme id of every
        /// [`StateHashCheckpoint`](Self::StateHashCheckpoint) in the
        /// stream.
        checkpoint: u64,
        /// Scheme id of every [`SpuStateHash`](Self::SpuStateHash) in the
        /// stream.
        spu: u64,
    },
    /// A unit's own instruction stopped it with a restartable state.
    /// Emitted once per stop, after `CommitApplied`.
    UnitStopped {
        /// Unit that stopped.
        unit: UnitId,
        /// The `SPU_Status` word: the stop code and the cause bits.
        status: u32,
        /// The `SPU_NPC` word: the address the unit resumes at.
        npc: u32,
    },
    /// A barrier instruction a unit retired, in retirement order among
    /// that unit's barriers. The record names where the program orders
    /// its storage accesses; the model gives the barrier no effect.
    Barrier {
        /// Unit that retired the barrier.
        unit: UnitId,
        /// Guest address of the barrier instruction.
        pc: u64,
        /// Which barrier it is.
        kind: TracedBarrierKind,
    },
    /// Per-step SPU state fingerprint at instruction retire.
    ///
    /// `hash` covers the registers, FPSCR, LSLR, IE, SRR0 and the
    /// reservation, under the scheme the stream's
    /// [`StateHashScheme`](Self::StateHashScheme) record names. The
    /// stream carries one per retired instruction while per-step tracing
    /// is active. A run holds several SPUs, so each record names its unit
    /// and counts steps per unit.
    SpuStateHash {
        /// Unit that retired the instruction.
        unit: UnitId,
        /// The unit's retired-instruction counter.
        step: u64,
        /// PC of the instruction that just retired.
        pc: u64,
        /// Hash of the SPU architectural state.
        hash: StateHash,
    },
    /// The non-register half of an SPU full-state snapshot at
    /// instruction retire.
    ///
    /// Opt-in `[lo, hi]` window only, never on the hot path. Eight
    /// [`SpuRegisters`](Self::SpuRegisters) records with the same `unit`
    /// and `step` follow it. Together they carry the full fingerprint
    /// input set of [`SpuStateHash`](Self::SpuStateHash), so a hash
    /// divergence always names the disagreeing field.
    SpuStateFull {
        /// Unit that retired the instruction.
        unit: UnitId,
        /// The unit's retired-instruction counter.
        step: u64,
        /// PC of the instruction that just retired.
        pc: u64,
        /// Floating-point status and control register.
        fpscr: u128,
        /// Local storage limit register.
        lslr: u32,
        /// Interrupt-enable state.
        interrupts_enabled: bool,
        /// State save and restore register 0.
        srr0: u32,
        /// Line address of the local reservation, if held.
        reservation_line: Option<u64>,
    },
    /// Sixteen registers of an SPU full-state snapshot, from register
    /// `first`.
    SpuRegisters {
        /// Unit the registers belong to.
        unit: UnitId,
        /// The step of the [`SpuStateFull`](Self::SpuStateFull) record
        /// they complete.
        step: u64,
        /// Number of the first register: 0, 16, ..., 112.
        first: u8,
        /// Registers `first..first + 16`, byte 0 of each the most
        /// significant.
        regs: [u128; 16],
    },
    /// A unit fetched from a changed code line before the sequence completed.
    ///
    /// A guest store changed the line, and the instruction-modification
    /// sequence did not complete for that line and that unit before the
    /// fetch.
    ///
    /// [PPC-Book2 p:11 s:1.8] the result of running the location is
    /// boundedly undefined; CellGov runs the stored word once the store
    /// commits. The runtime emits one record per line and unit until the
    /// next store to the line.
    UnsyncedCodeFetch {
        /// Unit that fetched.
        unit: UnitId,
        /// Guest address of the fetched word.
        pc: u64,
        /// Address space of the line; 0 is the boot space.
        space: u32,
        /// Base of the 128-byte line.
        line: u64,
        /// Unit whose store last changed the line.
        writer: UnitId,
        /// Runtime step that committed that store.
        store_step: u64,
        /// The steps of the sequence that ran after the store:
        /// [`SEQUENCE_DCBST`], [`SEQUENCE_SYNC`] and [`SEQUENCE_ICBI`].
        sequence: u8,
        /// Every store to the line since the sequence last invalidated it
        /// replaced a whole patch-class word (`b[l][a]` or `ori 0,0,0`)
        /// with another [PPC-Book2 p:13 s:1.8.1].
        patch_class: bool,
    },
    /// A PPU thread took a PPE interrupt at its vector, at the end of a
    /// step.
    InterruptDelivered {
        /// Unit that took the interrupt.
        unit: UnitId,
        /// Effective address of the interrupt vector, which names the
        /// interrupt class.
        vector: u64,
        /// The SRR0 the interrupt set.
        srr0: u64,
        /// Guest-time clock of the unit when it took the interrupt.
        time: GuestTicks,
    },
    /// A unit's hypercall; the runtime records it before it applies the answer.
    HypercallEntered {
        /// Unit that executed `sc` with LEV = 1.
        unit: UnitId,
        /// The hypercall number, from r11.
        number: u64,
        /// r3 to r10, in that order.
        args: [u64; 8],
        /// Address of the `sc`.
        pc: u64,
        /// PPE hardware thread of the unit, when the unit names one.
        thread: Option<u8>,
        /// What the hypervisor did with the call.
        disposition: TracedHypercallDisposition,
        /// Guest-time clock of the call.
        time: GuestTicks,
    },
    /// The registers a hypercall answer wrote.
    ///
    /// The runtime emits it when it stores the registers for the unit's
    /// next step. It pairs with the unit's most recent
    /// [`HypercallEntered`](Self::HypercallEntered). A refused hypercall
    /// has none.
    HypercallReturned {
        /// Unit that receives the answer.
        unit: UnitId,
        /// Value written to r3: an LV1 status code.
        status: u64,
        /// Values written to r4 onward; entries from `written` on are 0.
        outputs: [u64; 7],
        /// How many output registers the answer wrote.
        written: u8,
        /// Whether no per-number cost timed the call.
        untimed: bool,
        /// Guest-time clock when the runtime stored the answer.
        time: GuestTicks,
    },
    /// Bytes a unit sent to CellGov's logical console through a hypercall.
    HypervisorConsole {
        /// Unit that sent the bytes.
        unit: UnitId,
        /// Console id the send named.
        console: u64,
        /// How many bytes of `bytes` the send carried.
        len: u8,
        /// The bytes; entries from `len` on are 0.
        bytes: [u8; CONSOLE_RECORD_BYTES],
    },
}

impl TraceRecord {
    /// Tag byte that leads this record on the wire.
    pub fn tag(&self) -> u8 {
        match self {
            TraceRecord::RunIdentity { .. } => TAG_RUN_IDENTITY,
            TraceRecord::UnitScheduled { .. } => TAG_UNIT_SCHEDULED,
            TraceRecord::StepCompleted { .. } => TAG_STEP_COMPLETED,
            TraceRecord::CommitApplied { .. } => TAG_COMMIT_APPLIED,
            TraceRecord::StateHashCheckpoint { .. } => TAG_STATE_HASH_CHECKPOINT,
            TraceRecord::EffectEmitted { .. } => TAG_EFFECT_EMITTED,
            TraceRecord::UnitBlocked { .. } => TAG_UNIT_BLOCKED,
            TraceRecord::UnitWoken { .. } => TAG_UNIT_WOKEN,
            TraceRecord::PpuStateHash { .. } => TAG_PPU_STATE_HASH,
            TraceRecord::PpuStateFull { .. } => TAG_PPU_STATE_FULL,
            TraceRecord::HostInvariantBreak { .. } => TAG_HOST_INVARIANT_BREAK,
            TraceRecord::SyscallEntered { .. } => TAG_SYSCALL_ENTERED,
            TraceRecord::ReservedRegionRead { .. } => TAG_RESERVED_REGION_READ,
            TraceRecord::SyscallReturned { .. } => TAG_SYSCALL_RETURNED,
            TraceRecord::HostWrite { .. } => TAG_HOST_WRITE,
            TraceRecord::StateHashScheme { .. } => TAG_STATE_HASH_SCHEME,
            TraceRecord::UnitStopped { .. } => TAG_UNIT_STOPPED,
            TraceRecord::Barrier { .. } => TAG_BARRIER,
            TraceRecord::SpuStateHash { .. } => TAG_SPU_STATE_HASH,
            TraceRecord::SpuStateFull { .. } => TAG_SPU_STATE_FULL,
            TraceRecord::SpuRegisters { .. } => TAG_SPU_REGISTERS,
            TraceRecord::UnsyncedCodeFetch { .. } => TAG_UNSYNCED_CODE_FETCH,
            TraceRecord::InterruptDelivered { .. } => TAG_INTERRUPT_DELIVERED,
            TraceRecord::HypercallEntered { .. } => TAG_HYPERCALL_ENTERED,
            TraceRecord::HypercallReturned { .. } => TAG_HYPERCALL_RETURNED,
            TraceRecord::HypervisorConsole { .. } => TAG_HYPERVISOR_CONSOLE,
        }
    }

    /// Encoded length, tag byte included, of a record led by `tag`;
    /// `None` for a tag no variant owns.
    pub const fn encoded_len(tag: u8) -> Option<usize> {
        Some(match tag {
            TAG_UNIT_SCHEDULED => 1 + 8 * 4,
            TAG_STEP_COMPLETED => 1 + 8 + 1 + 8 + 8,
            TAG_COMMIT_APPLIED => 1 + 8 + 4 + 4 + 1 + 8,
            TAG_STATE_HASH_CHECKPOINT => 1 + 1 + 8,
            TAG_EFFECT_EMITTED => 1 + 8 + 4 + 1,
            TAG_UNIT_BLOCKED => 1 + 8 + 1,
            TAG_UNIT_WOKEN => 1 + 8 + 1,
            TAG_PPU_STATE_HASH => 1 + 8 * 3,
            TAG_PPU_STATE_FULL => {
                1 + 8 + 8 + 8 * 32 + 8 * 3 + 4 + 1 + 8 + 4 + 4 + 8 * 32 + 16 * 32 + 4 + 8
            }
            TAG_HOST_INVARIANT_BREAK => 1 + 1,
            TAG_SYSCALL_ENTERED => 1 + 8 + 8 + 8 * 8 + 1,
            TAG_RESERVED_REGION_READ => 1 + 8 * 3 + 4 + 4,
            TAG_SYSCALL_RETURNED => 1 + 8 * 3,
            TAG_RUN_IDENTITY => 1 + 4 + 8 * 3,
            TAG_HOST_WRITE => 1 + 1 + 4 + 8 + 4 + 4,
            TAG_STATE_HASH_SCHEME => 1 + 8 * 3,
            TAG_UNIT_STOPPED => 1 + 8 + 4 + 4,
            TAG_BARRIER => 1 + 8 + 8 + 1,
            TAG_SPU_STATE_HASH => 1 + 8 * 4,
            TAG_SPU_STATE_FULL => 1 + 8 * 3 + 16 + 4 + 1 + 4 + 1 + 8,
            TAG_SPU_REGISTERS => 1 + 8 + 8 + 1 + 16 * 16,
            TAG_UNSYNCED_CODE_FETCH => 1 + 8 + 8 + 4 + 8 + 8 + 8 + 1 + 1,
            TAG_INTERRUPT_DELIVERED => 1 + 8 * 4,
            TAG_HYPERCALL_ENTERED => 1 + 8 + 8 + 8 * 8 + 8 + 1 + 1 + 1 + 8,
            TAG_HYPERCALL_RETURNED => 1 + 8 + 8 + 8 * 7 + 1 + 1 + 8,
            TAG_HYPERVISOR_CONSOLE => 1 + 8 + 8 + 1 + CONSOLE_RECORD_BYTES,
            _ => return None,
        })
    }

    /// Trace level this record belongs to.
    pub fn level(&self) -> TraceLevel {
        match self {
            TraceRecord::RunIdentity { .. } => TraceLevel::Scheduling,
            TraceRecord::UnitScheduled { .. }
            | TraceRecord::StepCompleted { .. }
            | TraceRecord::UnitBlocked { .. }
            | TraceRecord::UnitWoken { .. }
            | TraceRecord::UnitStopped { .. }
            | TraceRecord::InterruptDelivered { .. } => TraceLevel::Scheduling,
            TraceRecord::CommitApplied { .. } => TraceLevel::Commits,
            TraceRecord::StateHashCheckpoint { .. }
            | TraceRecord::PpuStateHash { .. }
            | TraceRecord::PpuStateFull { .. }
            | TraceRecord::SpuStateHash { .. }
            | TraceRecord::SpuStateFull { .. }
            | TraceRecord::SpuRegisters { .. } => TraceLevel::Hashes,
            TraceRecord::EffectEmitted { .. }
            | TraceRecord::Barrier { .. }
            | TraceRecord::UnsyncedCodeFetch { .. } => TraceLevel::Effects,
            TraceRecord::HostInvariantBreak { .. } => TraceLevel::Scheduling,
            TraceRecord::SyscallEntered { .. } => TraceLevel::Scheduling,
            TraceRecord::ReservedRegionRead { .. } => TraceLevel::Hashes,
            TraceRecord::SyscallReturned { .. } => TraceLevel::Scheduling,
            TraceRecord::HypercallEntered { .. }
            | TraceRecord::HypercallReturned { .. }
            | TraceRecord::HypervisorConsole { .. } => TraceLevel::Scheduling,
            TraceRecord::HostWrite { .. } => TraceLevel::Commits,
            TraceRecord::StateHashScheme { .. } => TraceLevel::Hashes,
        }
    }
}

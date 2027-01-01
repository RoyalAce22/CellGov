//! Runtime type definitions: step result, step error, mode, and
//! factory aliases.

use crate::registry::RegisteredUnit;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::ExecutionStepResult;
use cellgov_lv2::{PpuThreadInitState, SpuInitState};
use cellgov_time::{Budget, Epoch, GuestTicks};

/// One pass of the runtime pipeline, returned by
/// [`crate::Runtime::step`] on success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeStep {
    /// This step's index, unit and space. [`crate::Runtime::commit_step`]
    /// commits the step only while this is the runtime's uncommitted last
    /// step, and [`crate::StepObservations::step`] carries the same index
    /// while the records are this step's.
    pub token: super::StepToken,
    /// The scheduled unit. The commit reads [`Self::token`], so a change
    /// here changes no commit.
    pub unit: UnitId,
    /// Execution result from `run_until_yield`.
    pub result: ExecutionStepResult,
    /// Emission order preserved; the runtime never reorders.
    pub effects: Vec<Effect>,
    /// Guest time after the step's consumed budget was applied.
    pub time_after: GuestTicks,
    /// Epoch observed at step completion (unchanged within a step;
    /// advances only at commit boundaries).
    pub epoch_after: Epoch,
    /// Units runnable when the scheduler chose [`Self::unit`].
    ///
    /// A step that fires a due DMA completion or timer wake at entry or
    /// in the time warp widens this set before the choice.
    /// [`crate::Runtime::commit_step`] takes the buffer back
    /// for the next step and leaves this empty.
    pub runnable: Vec<UnitId>,
    /// [`Self::unit`] with its issue pressure before the step, or `None`
    /// when that unit is not a PPE thread.
    pub ppe_pressure: Option<(UnitId, cellgov_exec::PpeIssuePressure)>,
    /// The line [`Self::unit`] held in its local reservation register as
    /// the step began, or `None`.
    ///
    /// The step checks the committed table for that line before its
    /// first instruction and raises the reservation lost event when the
    /// entry is gone. So the order of this step and another unit's store
    /// to the line decides what the step did, though the step emits no
    /// effect naming the line.
    ///
    /// [CBEA p:148 s:9.11.1] Lr is set when a snoop external to the MFC resets the reservation.
    pub entry_reservation: Option<u64>,
    /// The mailbox whose occupancy [`Self::unit`] read: its own inbound
    /// mailbox, which shares its id, when the registry holds one and the
    /// unit asked for its count. An SPU asks at the start of every step.
    ///
    /// The order of this step and a send or receive on that mailbox
    /// decides the count the unit saw, though the step emits no effect
    /// naming the mailbox.
    ///
    /// [CBEA p:135 s:9.5.3] the SPU_RdInMbox count is the number of messages in the inbound mailbox.
    pub mailbox_read: Option<cellgov_sync::MailboxId>,
}

/// Why a [`crate::Runtime::step`] call could not produce a step.
///
/// `VariantArray` publishes the whole set, so a sweep over every way a
/// step can refuse reads `StepError::VARIANTS` and a new variant
/// reaches it without anyone widening a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, strum::VariantArray)]
pub enum StepError {
    /// Terminal stall: registry empty or every unit Faulted / Finished.
    #[error("no runnable unit")]
    NoRunnableUnit,
    /// At least one unit Blocked, none runnable. Liveness probe, not
    /// semantic deadlock proof; the caller decides whether to inject
    /// a pending wake, advance time, or treat it as a stall.
    #[error("all units blocked")]
    AllBlocked,
    /// Deadlock detector: `max_steps` reached. Callers must abort.
    #[error("max-steps cap exceeded")]
    MaxStepsExceeded,
    /// The scheduled unit's clock plus the step budget, or plus the cost
    /// of a step that overran its budget, would pass `u64::MAX`.
    #[error("guest time would overflow u64")]
    TimeOverflow,
    /// `Runtime::restore_into` ran without a subsequent
    /// `Runtime::set_scheduler`. Presence is mechanically checked;
    /// internal-state consistency with `snap` is the caller's
    /// obligation.
    #[error(
        "Runtime::step called between restore_into and set_scheduler; \
         install a fresh scheduler after every restore_into"
    )]
    SchedulerNotReinstalled,
    /// CellGov's hypervisor refused a hypercall, which stops the run.
    ///
    /// The calling unit gets no answer, and every later step refuses the
    /// same way. `Runtime::hypervisor` names the refusal.
    #[error("CellGov's hypervisor refused a hypercall")]
    HypercallRefused,
    /// A host write would change a DMA window that a register file cannot
    /// settle, which stops the run.
    ///
    /// The write landed nothing, and every later step refuses the same
    /// way. [`crate::Runtime::unsettled_host_write`] names the writer and
    /// the file.
    #[error("a host write changes a DMA window that a register file cannot settle")]
    HostWriteUnsettled,
    /// The MFC of a physical SPU has a command that CellGov does not run,
    /// which stops the run.
    ///
    /// Every later step refuses the same way.
    /// [`crate::Runtime::refused_spu_mfc`] names the SPU and the reason.
    #[error("CellGov cannot go on with an MFC command of a physical SPU")]
    SpuMfcRefused,
    /// CellGov cannot go on with the FIFO of a GPU context, which stops the
    /// run.
    ///
    /// Every later step refuses the same way.
    /// [`crate::Runtime::refused_gpu_command`] names the context and the
    /// reason.
    #[error("CellGov cannot go on with the FIFO of a GPU context")]
    GpuCommandRefused,
}

/// Failure surface of an [`SpuFactory`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpuFactoryError {
    /// The architecture loader refused the guest-provided image.
    #[error("SPU image load failed: {detail}")]
    ImageLoad {
        /// Implementor-rendered architecture load failure.
        detail: String,
    },
}

/// Constructs an SPU unit when `Lv2Dispatch::RegisterSpu` fires.
pub type SpuFactory =
    Box<dyn Fn(UnitId, SpuInitState) -> Result<Box<dyn RegisteredUnit>, SpuFactoryError>>;

/// Constructs a child PPU unit when `Lv2Dispatch::PpuThreadCreate` fires.
///
/// The CLI boot path installs it, as it installs the [`SpuFactory`], so
/// `cellgov_core` stays independent of `cellgov_ppu`.
pub type PpuFactory = Box<dyn Fn(UnitId, PpuThreadInitState) -> Box<dyn RegisteredUnit>>;

/// Primary-thread seed a [`ProcessSpawnLoader`] reports after
/// installing a spawned image into its child space.
///
/// Architecture-specific ELF parsing stays with the loader's
/// implementor; the runtime consumes only these seeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnedProcessImage {
    /// Entry NIP (resolved OPD word, not the descriptor address).
    pub entry_code: u64,
    /// Entry r2/TOC (resolved OPD word).
    pub entry_toc: u64,
    /// Initial r1 for the primary thread.
    pub stack_top: u64,
    /// Initial LR; entered if the entry function returns.
    pub lr_sentinel: u64,
    /// `Some` when the loader staged an init pass (firmware
    /// module_starts) the host must run inside the child before its
    /// primary thread may execute; the runtime parks the primary
    /// behind a [`PendingChildInit`] until then.
    pub init_token: Option<u64>,
}

/// A spawned child whose primary thread is parked until the host runs
/// the init pass its loader staged under `init_token`; see
/// [`Runtime::take_pending_child_inits`] for the handshake.
///
/// [`Runtime::take_pending_child_inits`]: crate::Runtime::take_pending_child_inits
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingChildInit {
    /// Kernel pid minted for the child.
    pub pid: u32,
    /// The child's address space.
    pub space: crate::runtime::spaces::AddressSpaceId,
    /// The child's primary-thread unit, held `Blocked` by override.
    pub primary_unit: UnitId,
    /// The loader's token for the staged init pass.
    pub init_token: u64,
}

/// Lane fields of one pending child init:
///
/// 1. the pid
/// 2. the space
/// 3. the primary unit
/// 4. the init token
///
/// The exhaustive destructure makes a new field without a lane a
/// compile error.
impl cellgov_mem::lanes::LaneValue for PendingChildInit {
    fn lanes(&self, lanes: &mut cellgov_mem::lanes::ObjectLanes) {
        let Self {
            pid,
            space,
            primary_unit,
            init_token,
        } = *self;
        lanes.lane(1, 0, u64::from(pid));
        lanes.lane(2, 0, u64::from(space.raw()));
        lanes.lane(3, 0, primary_unit.raw());
        lanes.lane(4, 0, init_token);
    }
}

/// Failure surface of a [`ProcessSpawnLoader`].
///
/// Architecture-specific parse/load errors are rendered to text by
/// the implementor (this crate cannot name arch error types without
/// a backward DAG edge); memory errors keep their typed source.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcessSpawnLoadError {
    /// The child image's headers did not parse.
    #[error("child image parse failed: {detail}")]
    ImageParse {
        /// Implementor-rendered parse failure.
        detail: String,
    },
    /// The child space cannot fit the image.
    #[error("child region sizing failed: {detail}")]
    RegionSize {
        /// Implementor-rendered sizing failure.
        detail: String,
    },
    /// Installing the child's backing region failed.
    #[error("child region install failed: {source}")]
    RegionInstall {
        /// Rejection from the guest-memory region table.
        #[source]
        source: cellgov_mem::MemError,
    },
    /// Seeding the child's exit stub failed.
    #[error("child exit stub write failed: {source}")]
    ExitStubWrite {
        /// Rejection from the guest-memory commit path.
        #[source]
        source: cellgov_mem::MemError,
    },
    /// Loading the image's segments failed.
    #[error("child image load failed: {detail}")]
    ImageLoad {
        /// Implementor-rendered load failure.
        detail: String,
    },
}

/// Installs a spawned SELF's image into a fresh child-space memory
/// when `Lv2Dispatch::ProcessSpawn` fires. The loader does the region
/// installs, the segment loads and the stack placement. On `Err` the
/// runtime rolls the spawn back and fails the syscall. The last argument
/// is the runtime's step count, for what the loader reports.
pub type ProcessSpawnLoader = Box<
    dyn Fn(
        &[u8],
        &mut cellgov_mem::GuestMemory,
        super::spaces::AddressSpaceId,
        usize,
    ) -> Result<SpawnedProcessImage, ProcessSpawnLoadError>,
>;

/// Controls which trace records emit and whether per-instruction
/// state-hash fingerprints are captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeMode {
    /// No trace records, no per-instruction hashes.
    FaultDriven,
    /// Commit + block/wake records + per-instruction hashes.
    DeterminismCheck,
    /// All trace records + per-instruction hashes.
    FullTrace,
}

/// All current modes return 256 (the throughput batch size).
pub fn default_budget_for_mode(mode: RuntimeMode) -> Budget {
    match mode {
        RuntimeMode::FullTrace | RuntimeMode::FaultDriven | RuntimeMode::DeterminismCheck => {
            Budget::new(256)
        }
    }
}

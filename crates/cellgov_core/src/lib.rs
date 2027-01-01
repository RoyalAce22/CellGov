#![deny(unused_must_use)]
#![cfg_attr(test, allow(clippy::unwrap_used))]
#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_macros,
        clippy::print_stdout,
        clippy::print_stderr,
        clippy::dbg_macro
    )
)]
//! Top-level runtime orchestration: the `Runtime` struct, scheduler loop,
//! unit registry, commit coordination, and stable-ordering rules. No
//! architecture-specific logic; only traits and immutable data packets
//! cross crate boundaries.

pub mod commit;
pub mod registry;
pub mod rsx;
pub mod runtime;
pub mod scheduler;
pub mod syscall_table;
pub mod timer_queue;

pub use cellgov_lv2::FirstInvariantBreak;
pub use commit::{BlockReason, CommitContext, CommitError, CommitOutcome, CommitPipeline};
pub use registry::{RegisteredUnit, UnitRegistry};
pub use runtime::{
    default_budget_for_mode, AddressSpaceId, CallEvent, CallNumber, CallRecord, CallReturn,
    CodeWrite, CodeWriteWitness, GapSite, GpuCommandStop, HostInvariantBreak, HostWrite,
    MfcException, PendingChildInit, ProcessSpawnLoadError, ProcessSpawnLoader, RefusedGpuCommand,
    RefusedSpuAreaAccess, RefusedSpuMfc, ReservedRead, Runtime, RuntimeMode, RuntimeSnapshot,
    RuntimeStep, RuntimeTap, SpaceError, SpawnedProcessImage, SpuAreaBases, SpuAreaError,
    SpuAreaRefusal, SpuFactory, SpuFactoryError, SpuMfcStop, SpuThreadFailure, StepError,
    StepIndex, StepObservations, StepToken, UnsettledHostWrite, UnsyncedCodeFetch,
    DEFAULT_DMA_LATENCY_TICKS, SPU_AREA_LABEL, SPU_AREA_WINDOWS, SPU_PRIVILEGE_1_LABEL,
    SPU_PRIVILEGE_1_WINDOWS,
};
pub use scheduler::{LowestClockScheduler, RoundRobinScheduler, Scheduler};
pub use syscall_table::SyscallResponseTable;
pub use timer_queue::{TimerWake, TimerWakeKind, TimerWakeQueue};

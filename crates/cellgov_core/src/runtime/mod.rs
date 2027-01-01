//! Step driver and commit pipeline over registered units and guest memory.
//!
//! Every observable output is a function of runtime state, registry
//! contents and scheduler decisions, so nothing here reads host time or
//! iterates a `HashMap`.
//!
//! A child process exit finishes its own units. A boot process exit
//! finishes every registered unit. Both cancel the finished units' timers
//! and drop their parked responses. DMA, timer, and sync wakes must skip
//! finished units, even if a retained waiter or transfer still names one.

mod accessors;
mod calls;
mod code_coherence;
mod code_writes;
mod commit_step;
mod commit_trace;
mod construction;
mod decrementer_wake;
mod device_interrupt;
mod device_timer;
mod display_clock;
mod dma;
mod held_inputs;
mod host_write;
mod hypercall;
mod lv2_dispatch;
mod mask_stores;
mod mem_helpers;
mod mfc_exception;
mod observations;
mod park;
mod ppe_placement;
mod ppu_create;
mod problem_state;
mod process_spawn;
mod raw_spu_window;
mod rsx_channels;
mod segment_load;
mod snapshot;
mod spaces;
mod spu_area;
mod spu_channels;
mod spu_commands;
mod spu_control;
mod spu_privilege_1;
mod spu_proxy;
mod spu_reset;
mod spu_run;
mod spu_slb;
mod spu_thread_stop;
mod spu_user_event;
mod spu_window;
mod state;
mod state_hash;
mod step;
mod storage_completion;
mod sync_wakes;
mod tap;
mod timer;
mod trace_bridge;
mod types;
mod unit_clocks;
mod unit_stop;

pub use calls::{CallEvent, CallNumber, CallRecord, CallReturn, GapSite, ReservedRead};
pub use code_coherence::UnsyncedCodeFetch;
pub use code_writes::{CodeWrite, CodeWriteWitness};
pub use construction::DEFAULT_DMA_LATENCY_TICKS;
pub use host_write::{HostWrite, UnsettledHostWrite};
pub use mfc_exception::MfcException;
pub use observations::{HostInvariantBreak, StepIndex, StepObservations, StepToken};
pub use rsx_channels::{GpuCommandStop, RefusedGpuCommand};
pub use snapshot::RuntimeSnapshot;
pub use spaces::{AddressSpaceId, SpaceError};
pub use spu_area::{
    RefusedSpuAreaAccess, SpuAreaBases, SpuAreaError, SpuAreaRefusal, SPU_AREA_LABEL,
    SPU_AREA_WINDOWS,
};
pub use spu_commands::{RefusedSpuMfc, SpuMfcStop};
pub use spu_privilege_1::{SPU_PRIVILEGE_1_LABEL, SPU_PRIVILEGE_1_WINDOWS};
pub use spu_thread_stop::SpuThreadFailure;
pub use state::Runtime;
pub use tap::RuntimeTap;
pub use types::{
    default_budget_for_mode, PendingChildInit, PpuFactory, ProcessSpawnLoadError,
    ProcessSpawnLoader, RuntimeMode, RuntimeStep, SpawnedProcessImage, SpuFactory, SpuFactoryError,
    StepError,
};

#[cfg(test)]
#[path = "tests/runtime_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/sync_state_lanes_tests.rs"]
mod sync_state_lanes_tests;

#[cfg(test)]
#[path = "tests/sync_state_golden_tests.rs"]
mod sync_state_golden_tests;

#[cfg(test)]
#[path = "tests/sync_state_pending_fields_tests.rs"]
mod sync_state_pending_fields_tests;

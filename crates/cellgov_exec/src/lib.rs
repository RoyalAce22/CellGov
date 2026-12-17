//! Seam between architecture interpreters and the runtime.
//!
//! Owns the `ExecutionUnit` trait, its input `ExecutionContext`, its
//! return-shape `ExecutionStepResult`, the `YieldReason` vocabulary,
//! and a `FakeIsaUnit` for pressure-testing the runtime contract
//! without a real arch unit. [`operand`] holds the operand-field
//! arithmetic the PPU and SPU fuzz descriptors share.
//!
//! No dependency on a concrete scheduler. Architecture-specific
//! decoding lives in `cellgov_ppu` / `cellgov_spu`, not here.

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

pub mod barrier;
pub mod code_event;
pub mod context;
pub mod fake_isa;
pub mod interrupt_return;
pub mod operand;
pub mod problem_state;
pub mod stall;
pub mod step_result;
pub mod stop;
pub mod unit;
pub mod yield_reason;

pub use barrier::{BarrierKind, RetiredBarrier};
pub use code_event::CodeEvent;
pub use context::{ExecutionContext, MfcOrderingView, ResumeKind};
pub use fake_isa::{FakeIsaUnit, FakeOp};
pub use interrupt_return::{
    BoundaryRegisters, CompareFields, CompareResult, SaveRestore, CTR_WRITE, LR_WRITE,
};
pub use problem_state::{OutMailboxes, ProblemStateError, SignalNotifier};
pub use stall::{ChannelStall, StallWake};
pub use step_result::{
    DataAccessFault, ExecutionStepResult, FaultRegisterDump, InterruptRecord, LocalDiagnostics,
};
pub use stop::{RestartError, StopRegisters};
pub use unit::{
    DeratClass, ExecutionUnit, L2Task, L2TaskKind, PpeIssuePressure, PpuFingerprint,
    SpuFingerprint, UnitStatus,
};
pub use yield_reason::YieldReason;

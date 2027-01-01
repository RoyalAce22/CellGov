//! Defines the execution contract between architecture interpreters and the runtime.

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

pub mod area_mfc;
pub mod barrier;
pub mod code_event;
pub mod context;
pub mod fake_isa;
pub mod interrupt_return;
pub mod mfc_translation;
pub mod operand;
pub mod problem_state;
pub mod stall;
pub mod step_result;
pub mod stop;
pub mod unit;
pub mod yield_reason;

pub use area_mfc::{
    last_translated_address, AreaMainStorage, AreaMfc, MfcRefusal, RefusedMfcCommand,
};
pub use barrier::{BarrierKind, RetiredBarrier};
pub use code_event::CodeEvent;
pub use context::{ExecutionContext, MfcOrderingView, ResumeKind};
pub use fake_isa::{FakeIsaUnit, FakeOp};
pub use interrupt_return::{
    BoundaryRegisters, CompareFields, CompareResult, ExternalRaiser, SaveRestore, CTR_WRITE,
    LR_WRITE,
};
pub use mfc_translation::{
    MfcAccess, MfcPage, MfcSlbEntry, MfcTranslationError, MfcTranslationRegisters, MfcTranslator,
};
pub use problem_state::{
    ChannelPort, OutMailboxes, ProblemStateError, SignalNotifier, UnsourcedChannels,
};
pub use stall::{ChannelStall, StallWake};
pub use step_result::{
    DataAccessFault, ExecutionStepResult, FaultRegisterDump, InterruptRecord, LocalDiagnostics,
    ProblemStateEntry,
};
pub use stop::{RestartError, StopRegisters};
pub use unit::{
    DeratClass, ExecutionUnit, L2Task, L2TaskKind, PpeIssuePressure, PpuFingerprint,
    SpuFingerprint, UnitStatus,
};
pub use yield_reason::YieldReason;

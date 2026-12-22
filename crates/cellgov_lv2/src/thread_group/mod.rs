//! Manages SPU thread groups over their lifecycle.
//! Group ids increase from 1. The table reserves 0.

mod errors;
mod table;
mod types;

pub use errors::{
    BindQueueError, CreateGroupError, DestroyGroupError, ExitStatusError, InitializeThreadError,
    NotifySpuFinishedError, RecordSpuError, RunControlError, SetLimitsError, SetPriorityError,
    TerminateGroupError, UnbindQueueError,
};
pub use table::ThreadGroupTable;
pub use types::{
    GroupKind, GroupRequest, GroupState, ThreadGroup, ThreadSlot, MAX_SLOTS_PER_GROUP,
};

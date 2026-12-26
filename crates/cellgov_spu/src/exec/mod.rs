//! SPU instruction execution: translates decoded instructions into
//! `SpuState` mutations and `Effect` packets.

mod branch;
mod channel;
mod compare;
mod constant;
mod dispatch;
mod double;
mod estimate;
mod float;
mod integer;
mod lanes;
mod logical;
mod ls;
mod mfc;
mod outcome;
mod shift;
mod slots;
mod storage;

pub(crate) use channel::channel_count;
pub use dispatch::{execute, execute_in};
pub(crate) use float::to_integer_can_refuse;
pub(crate) use mfc::{invalid_command, mfc_barrier_kind, owned_atomic_byte, start_held_lists};
pub use outcome::{SpuFault, SpuStepOutcome};
pub(crate) use storage::StepStorage;
pub use storage::{Cacheable, MainStorage};

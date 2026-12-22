//! Stores LV2's PPU threads and their [`GuestBlockReason`] values.
//! The runtime sees `UnitStatus::Blocked`. LV2 uses the block reason to decide when the thread can run again.

mod block_reason;
mod id;
mod stack;
mod table;
mod thread;

pub use block_reason::{EventFlagWaitMode, GuestBlockReason};
pub use id::{PpuThreadId, PpuThreadIdAllocator};
pub(crate) use stack::place_child_stack;
pub use stack::{ThreadStack, ABI_MIN_STACK_FRAME};
pub use table::PpuThreadTable;
pub use thread::{AddJoinWaiter, PpuThread, PpuThreadAttrs, PpuThreadState, StartThread};

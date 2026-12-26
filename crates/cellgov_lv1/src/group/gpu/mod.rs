//! The GPU hypercalls.
//!
//! The group answers `gpu_open`, `gpu_memory_allocate` and
//! `gpu_context_allocate` at 4.93.
//!
//! [`GpuState`] holds the state of the group.

mod context;
mod memory;
mod open;
mod registration;

pub use context::GpuContext;
pub use memory::{GpuMemoryAllocation, GpuMemoryShare};
pub use open::{GpuOpen, GpuRegions};
pub(crate) use registration::GROUP;
pub use registration::{GpuChange, GpuState};

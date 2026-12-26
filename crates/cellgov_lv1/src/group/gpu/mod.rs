//! The GPU hypercalls.
//!
//! The group answers `gpu_open` and `gpu_memory_allocate` at 4.93.
//!
//! [`GpuState`] holds the state of the group.

mod memory;
mod open;
mod registration;

pub use memory::{GpuMemoryAllocation, GpuMemoryShare};
pub use open::{GpuOpen, GpuRegions};
pub(crate) use registration::GROUP;
pub use registration::{GpuChange, GpuState};

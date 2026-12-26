//! The GPU hypercalls.
//!
//! The group answers `gpu_open`, `gpu_memory_allocate`,
//! `gpu_context_allocate`, `gpu_context_iomap` and
//! `gpu_context_attribute` at 4.93.
//!
//! [`GpuState`] holds the state of the group.

mod attribute;
mod context;
mod control;
mod device;
mod iomap;
mod memory;
mod open;
mod registration;

pub use context::GpuContext;
pub use control::{GpuContextControl, GpuDisplayBuffer, GpuFifoSetup};
pub use device::{GpuCursor, GpuDevice, GpuHead, GpuTile};
pub use memory::{GpuMemoryAllocation, GpuMemoryShare};
pub use open::{GpuOpen, GpuRegions};
pub(crate) use registration::GROUP;
pub use registration::{GpuChange, GpuState};

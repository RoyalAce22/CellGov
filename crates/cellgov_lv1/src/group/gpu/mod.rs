//! The GPU hypercalls.
//!
//! The group answers `gpu_open`, `gpu_device_map`, `gpu_device_unmap`,
//! `gpu_memory_allocate`, `gpu_memory_free`, `gpu_context_allocate`,
//! `gpu_context_free`, `gpu_context_iomap`, `gpu_context_attribute`,
//! `gpu_context_intr`, `gpu_attribute` and `gpu_get_info` at 4.93.
//!
//! [`GpuState`] holds the state of the group.

mod attribute;
mod audio_output;
pub(crate) mod channel_memory;
mod context;
mod context_free;
mod control;
mod device;
mod device_map;
mod device_unmap;
mod display;
pub(crate) mod display_event;
mod display_frequency;
mod driver_info;
mod flip;
mod frame_buffer_copy;
mod gpu_attribute;
mod info;
mod interrupt;
mod iomap;
mod memory;
mod memory_free;
mod mode_registers;
mod open;
mod outlet;
pub(crate) mod region_page;
mod registration;
pub(crate) mod software_method;
mod storage;

pub(crate) use audio_output::audio_init_changes_nothing;
pub use context::GpuContext;
pub use control::{GpuContextControl, GpuDisplayBuffer, GpuFifoSetup};
pub use device::{GpuCursor, GpuDevice, GpuHead, GpuTile};
pub use device_map::GpuDeviceRegion;
pub use display::GpuDisplay;
pub use display_event::DisplayEvent;
pub use display_frequency::{GpuDisplayFrequency, GpuEventSource};
pub use flip::{GpuFlipRecord, GpuFlips, GpuHeadFlip, GpuQueuedFlip};
pub use memory::{GpuMemoryAllocation, GpuMemoryShare};
pub use mode_registers::GpuModeRegisters;
pub use open::{GpuOpen, GpuRegions};
pub(crate) use registration::GROUP;
pub use registration::{GpuChange, GpuState};
pub use software_method::{GpuSoftwareMethod, GpuSoftwareMethodError};
pub use storage::{install_gpu_memory, GPU_LV1_AREA_BASE};

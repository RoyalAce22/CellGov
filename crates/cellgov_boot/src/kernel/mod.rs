//! The LV2 kernel of record, and a run of an LV2 kernel under CellGov's
//! hypervisor.
//!
//! The kernel of record is the stored kernel of the firmware a boot
//! selected, decrypted and mapped at its link address. When a boot has no
//! kernel of record, [`kernel_of_record`] returns a [`KernelUnavailable`]
//! that says why, and the boot keeps the Rust LV2.
//!
//! [`run_kernel_with_services`] runs a kernel ELF from its entry, with no
//! title, until the first thing CellGov does not model.
//! [`KernelServices`] holds what the host gives that run besides the
//! kernel.

mod acquire;
mod device_mmio;
mod disk_volume;
mod flash_volume;
mod from_entry;
mod gpu_access;
mod host_dependence;
mod host_tree;
mod map;
mod program_path;
mod program_text;
mod progress;
mod segment_service;
mod spe_area;
mod spe_translation;
mod stop_gap;
mod system_calls;

pub use acquire::{kernel_of_record, KernelUnavailable, LoadedKernel};
pub use device_mmio::{
    DeviceMmioAccess, DeviceMmioCause, DeviceMmioError, DeviceOwnedAccess, DeviceOwnedCause,
    DeviceOwner, MmioRealRefusal,
};
pub use disk_volume::{CacheVolume, DiskVolume, DiskVolumeError};
pub use flash_volume::{FlashVolume, FlashVolumeError};
pub use from_entry::{
    kernel_partition, run_kernel_from_entry, run_kernel_narrated, run_kernel_traced,
    run_kernel_watched, run_kernel_with_services, KernelHypercall, KernelHypercallSite,
    KernelPosition, KernelRun, KernelRunError, KernelRunStop, KernelServices, KernelStorageRequest,
    KernelSystemCall, TracedKernelRun, RECENT_PCS,
};
pub use gpu_access::{GpuAccess, GpuWindow};
pub use host_dependence::HostDependence;
pub use host_tree::HostTreeError;
pub use map::{KernelImage, KernelMapError};
pub use program_path::program_paths;
pub use progress::{FirstProcess, KernelProgress, KernelWork};
pub use segment_service::{SegmentServiceUnavailable, SelfSegmentService};
pub use spe_area::{SpeAreaAccess, SpeAreaCause};

#[cfg(test)]
#[path = "tests/host_tree_support.rs"]
mod host_tree_support;

#[cfg(test)]
#[path = "tests/host_tree_depth_tests.rs"]
mod host_tree_depth_tests;

#[cfg(test)]
#[path = "tests/missing_tree_tests.rs"]
mod missing_tree_tests;

#[cfg(test)]
#[path = "tests/map_tests.rs"]
mod map_tests;

#[cfg(test)]
#[path = "tests/acquire_tests.rs"]
mod acquire_tests;

#[cfg(test)]
#[path = "tests/from_entry/from_entry_tests.rs"]
mod from_entry_tests;

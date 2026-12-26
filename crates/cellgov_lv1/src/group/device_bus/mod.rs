//! The device bus hypercalls: open and close, the MMIO and DMA regions,
//! the I/O segments and the IOMMU entries.
//!
//! The group answers these calls:
//! - `open_device` for devices 0, 1 and 2 of bus 1, the first devices
//!   that the 4.93 kernel opens, for the storage bus, for each device of
//!   the 4.93 storage bus table, and for each bus 4 device that lv1 finds
//!   absent;
//! - `close_device` for devices 0, 1 and 2 of bus 1, for a storage bus
//!   that the partition does not hold open, and for each bus 4 device
//!   that lv1 finds absent;
//! - `allocate_device_dma_region`, `free_device_dma_region` and
//!   `map_device_dma_region` for devices 0, 1 and 2 of bus 1;
//! - `allocate_device_dma_region` for the first region of device 4 of
//!   the storage bus, `map_device_dma_region` for the first mapping of
//!   that device, and both for each bus 4 device that lv1 finds absent;
//! - `free_device_dma_region` and `unmap_device_dma_region` for device 4
//!   of the storage bus, and for each bus 4 device that lv1 finds absent;
//! - `map_device_mmio_region` for devices 0 and 1 of bus 1, and for
//!   device 2 of bus 1 that the partition does not hold open;
//! - `unmap_device_mmio_region` and `unmap_device_dma_region` for devices
//!   0, 1 and 2 of bus 1;
//! - `allocate_io_segment` for each call whose size holds one page or
//!   more, or that fails one of lv1's checks;
//! - `release_io_segment` for segments 0 to 7, or for a call that fails
//!   one of lv1's checks that need no state;
//! - `put_iopte` for I/O id 1 in segments 0 to 7, or for a call that
//!   fails one of lv1's checks that need no state.
//!
//! [`DeviceBusState`] holds the state of the group.

mod close;
mod dma_free;
mod dma_map;
mod dma_pool;
mod dma_region;
mod dma_unmap;
mod io_segment;
mod io_segment_release;
mod iopte;
mod mmio_map;
mod mmio_unmap;
mod open;
mod registration;
mod storage_dma_free;
mod storage_dma_map;
mod storage_dma_region;
mod storage_dma_unmap;

pub use dma_map::DmaMapping;
pub use dma_region::DmaRegion;
pub use io_segment::IoSegment;
pub use iopte::{IoPage, IoPageTableEntry};
pub use mmio_map::MmioMapping;
pub use open::{OpenDevice, StorageBusOpen, StorageDeviceOpen};
pub(crate) use registration::GROUP;
pub use registration::{DeviceBusChange, DeviceBusState, StorageDevicePort};

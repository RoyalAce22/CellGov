//! The storage device hypercalls: flash, HDD and Blu-ray storage.
//!
//! The group answers `storage_read`, `storage_write` and
//! `storage_get_async_status` for the disk and the flash device, and the
//! last one for the Blu-ray drive that CellGov declares in [`drive`]. The
//! module [`disk`] has the ATA commands to the disk. The group also
//! answers the same three hypercalls to the notification device, device -1
//! of the storage bus:
//! - `storage_read` (hypercall 245), which reports a storage device;
//! - `storage_write` (hypercall 246), which makes a request;
//! - `storage_get_async_status` (hypercall 249), which gives the
//!   partition a completed request.
//!
//! It also answers five calls to storage devices:
//! - `storage_send_device_command` (hypercall 248), which starts a
//!   command on a storage device;
//! - `storage_create_region` (hypercall 250), whose checks of a new
//!   region it answers;
//! - `storage_delete_region` (hypercall 251), whose checks of a
//!   deletion of a region it answers;
//! - `storage_set_region_acl` (hypercall 252), whose checks of a change
//!   of an access entry it answers;
//! - `storage_get_region_acl` (hypercall 253), which gives an access
//!   entry of a region.
//!
//! It keeps these values:
//! - the notification requests that lv1 holds for the partition;
//! - the event mask of the partition's storage bus open;
//! - the storage devices that lv1 registered for the partition, whose
//!   repository nodes [`device_registration`] answers;
//! - the number of storage devices that lv1 reported to the partition;
//! - the notification read that lv1 holds waiting for the partition;
//! - the device commands that lv1 holds for the partition;
//! - the requests that the disk holds for the partition;
//! - the sectors that the partition wrote.

mod command;
pub(crate) mod device_mapping;
pub(crate) mod device_read;
pub(crate) mod device_registration;
pub(crate) mod device_write;
pub(crate) mod disk;
pub(crate) mod drive;
mod read;
mod region;
mod region_acl;
mod region_acl_set;
mod region_delete;
mod registration;
mod status;
mod write;
mod written_sectors;

pub use device_read::StorageCompletion;
pub(crate) use registration::GROUP;
pub use registration::{
    DeviceCommand, NotifyRequest, StorageChange, StorageRequest, StorageRequestKind, StorageState,
    WaitingRead,
};
pub use written_sectors::SectorPlace;

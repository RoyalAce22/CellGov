//! The storage group's registration, its state and the changes an
//! answer carries to it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use cellgov_event::UnitId;
use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_mem::scheme::{HashedSurface, Stamp};
use cellgov_ps3_abi::lv1::storage_device_read::DEVICE_REQUEST_TAGS;
use cellgov_time::GuestTicks;

use super::written_sectors::{SectorPlace, WrittenSectors, WRITTEN_SECTOR_SOURCE};
use super::{command, read, region, region_acl, region_acl_set, region_delete, status, write};
use crate::group::state::StateChange;
use crate::group::table::Group;

/// The storage group's registration.
#[allow(
    clippy::single_range_in_vec_init,
    reason = "`lanes` is the list of the group's lane ranges, and this group has one range"
)]
pub(crate) const GROUP: Group = Group {
    name: "storage",
    hypercalls: &[
        read::HYPERCALLS,
        write::HYPERCALLS,
        command::HYPERCALLS,
        status::HYPERCALLS,
        region::HYPERCALLS,
        region_acl::HYPERCALLS,
        region_acl_set::HYPERCALLS,
        region_delete::HYPERCALLS,
    ],
    lanes: &[208..=215],
    hashed_surfaces: &[
        HashedSurface {
            name: "the notification requests that lv1 holds for the partition",
            source: Some(NOTIFY_REQUEST_SOURCE),
            stamp: Stamp::Version(33),
        },
        HashedSurface {
            name: "the event mask of the partition's storage bus open",
            source: Some(NOTIFY_EVENT_MASK_SOURCE),
            stamp: Stamp::Version(33),
        },
        HashedSurface {
            name: "the storage devices that lv1 registered for the partition",
            source: Some(REGISTERED_DEVICE_SOURCE),
            stamp: Stamp::Version(34),
        },
        HashedSurface {
            name: "the number of storage devices that lv1 reported to the partition",
            source: Some(REPORTED_DEVICES_SOURCE),
            stamp: Stamp::Version(34),
        },
        HashedSurface {
            name: "the notification read that lv1 holds waiting for the partition",
            source: Some(WAITING_READ_SOURCE),
            stamp: Stamp::Version(34),
        },
        HashedSurface {
            name: "the device commands that lv1 holds for the partition",
            source: Some(DEVICE_COMMAND_SOURCE),
            stamp: Stamp::Version(36),
        },
        HashedSurface {
            name: "the buffers, the due time and the status of a device command",
            source: Some(DEVICE_COMMAND_SOURCE),
            stamp: Stamp::Version(54),
        },
        HashedSurface {
            name: "the requests that the disk holds for the partition",
            source: Some(STORAGE_REQUEST_SOURCE),
            stamp: Stamp::Version(52),
        },
        HashedSurface {
            name: "the kind of a request that the disk holds",
            source: Some(STORAGE_REQUEST_SOURCE),
            stamp: Stamp::Version(53),
        },
        HashedSurface {
            name: "the command block and the data address of an ATA command that the disk holds",
            source: Some(STORAGE_REQUEST_SOURCE),
            stamp: Stamp::Version(54),
        },
        HashedSurface {
            name: "the sectors that the partition wrote",
            source: Some(WRITTEN_SECTOR_SOURCE),
            stamp: Stamp::Version(53),
        },
    ],
};

/// The lane source of the notification requests: one object for each
/// request, keyed by its tag.
pub(crate) const NOTIFY_REQUEST_SOURCE: u8 = 208;

/// The lane source of the event mask: object 0 while lv1 holds a mask
/// for the partition.
pub(crate) const NOTIFY_EVENT_MASK_SOURCE: u8 = 209;

/// The lane source of the registered storage devices: one object for
/// each device, keyed by its id.
pub(crate) const REGISTERED_DEVICE_SOURCE: u8 = 210;

/// The lane source of the number of reported devices: object 0 while the
/// number is not 0.
pub(crate) const REPORTED_DEVICES_SOURCE: u8 = 211;

/// The lane source of the waiting notification read: object 0 while lv1
/// holds one.
pub(crate) const WAITING_READ_SOURCE: u8 = 212;

/// The lane source of the device commands: one object for each command,
/// keyed by 16 times its device id plus its tag.
pub(crate) const DEVICE_COMMAND_SOURCE: u8 = 213;

/// The lane source of the requests that the disk holds: one object for
/// each request, keyed by its tag.
pub(crate) const STORAGE_REQUEST_SOURCE: u8 = 214;

/// What the disk does for a [`StorageRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageRequestKind {
    /// The disk reads sectors into the buffer.
    Read,
    /// The disk writes sectors from the buffer.
    Write,
    /// The disk writes its cache to the medium. The request names no
    /// sectors and no buffer, so `region`, `start`, `count`, `flags` and
    /// `buffer` are 0.
    Flush,
    /// The disk runs the ATA command of a command block, and writes its
    /// answer to the buffer. `region`, `start`, `count` and `flags` are 0.
    Ata {
        /// The real address of CellGov's storage of the command block.
        block: u64,
        /// The logical partition address of the data buffer, the call's r7.
        data_address: u64,
    },
}

/// A request that the disk holds for the partition: a request to the disk,
/// or one to the flash device, whose sectors are in a region of the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageRequest {
    /// What the disk does for the request.
    pub kind: StorageRequestKind,
    /// The id on the storage bus of the device that the call names.
    pub device: u64,
    /// The tag that lv1 gave the request, below 16.
    pub tag: u8,
    /// The region id that the call names.
    pub region: u64,
    /// The first sector, relative to the region.
    pub start: u64,
    /// The number of sectors.
    pub count: u64,
    /// The flags of the request: 0 or
    /// [`DEVICE_READ_THROUGH_DEVICE_0_FLAG`](cellgov_ps3_abi::lv1::storage_device_read::DEVICE_READ_THROUGH_DEVICE_0_FLAG).
    /// A write also has
    /// [`DEVICE_WRITE_FLAG`](cellgov_ps3_abi::lv1::storage_device_write::DEVICE_WRITE_FLAG),
    /// whether the call set it or not.
    pub flags: u64,
    /// The real address of CellGov's storage of the buffer, or 0 for a
    /// request of no sectors.
    pub buffer: u64,
    /// The guest time at which the disk completes the request.
    pub due: GuestTicks,
    /// The status with which the disk completed the request, or `None`
    /// while the request waits.
    pub completion: Option<u64>,
    /// The unit that made the call. Only a refusal of the completion names
    /// it, so the state hash leaves it out.
    pub caller: UnitId,
    /// The address of the call's `sc`, which the state hash also leaves
    /// out.
    pub pc: u64,
}

impl LaneValue for StorageRequest {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.device);
        lanes.lane(2, 0, u64::from(self.tag));
        lanes.lane(3, 0, self.region);
        lanes.lane(4, 0, self.start);
        lanes.lane(5, 0, self.count);
        lanes.lane(6, 0, self.buffer);
        lanes.lane(7, 0, self.due.raw());
        if let Some(status) = self.completion {
            lanes.lane(8, 0, 1);
            lanes.lane(9, 0, status);
        }
        lanes.lane(10, 0, self.flags);
        let kind = match self.kind {
            StorageRequestKind::Read => 0,
            StorageRequestKind::Flush => 1,
            StorageRequestKind::Write => 2,
            StorageRequestKind::Ata {
                block,
                data_address,
            } => {
                lanes.lane(12, 0, block);
                lanes.lane(13, 0, data_address);
                3
            }
        };
        lanes.lane(11, 0, kind);
    }
}

/// A command to the Blu-ray drive that lv1 holds for the partition, until
/// the partition takes its status.
///
/// The drive runs the waiting commands one at a time, in the order of the
/// calls. The waiting command with the lowest `due` is the one that runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceCommand {
    /// The device id on the storage bus.
    pub device: u64,
    /// The tag that lv1 gave the request, below 16.
    pub tag: u8,
    /// The command id, the low word of the call's r4.
    pub command: u32,
    /// The real address of CellGov's storage of the data buffer, or 0 for
    /// a call that names no data.
    pub data: u64,
    /// The data length, the low word of the call's r8.
    pub data_bytes: u64,
    /// The logical partition address of the data buffer, the call's r7.
    pub data_address: u64,
    /// The real address of CellGov's storage of the command buffer, or 0
    /// for a call that names no command buffer.
    pub block: u64,
    /// The command length, the low word of the call's r6.
    pub block_bytes: u64,
    /// The guest time at which the drive completes the command.
    pub due: GuestTicks,
    /// The status with which lv1 completed the command, or `None` while the
    /// command waits.
    pub completion: Option<u64>,
    /// The unit that made the call. Only a refusal of the completion names
    /// it, so the state hash leaves it out.
    pub caller: UnitId,
    /// The address of the call's `sc`, which the state hash also leaves
    /// out.
    pub pc: u64,
}

impl DeviceCommand {
    /// The command's lane object under [`DEVICE_COMMAND_SOURCE`].
    pub(crate) fn key(&self) -> u64 {
        self.device
            .wrapping_mul(16)
            .wrapping_add(u64::from(self.tag))
    }
}

impl LaneValue for DeviceCommand {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.device);
        lanes.lane(2, 0, u64::from(self.tag));
        lanes.lane(3, 0, u64::from(self.command));
        lanes.lane(4, 0, self.data);
        lanes.lane(5, 0, self.data_bytes);
        lanes.lane(6, 0, self.data_address);
        lanes.lane(7, 0, self.block);
        lanes.lane(8, 0, self.block_bytes);
        lanes.lane(9, 0, self.due.raw());
        if let Some(status) = self.completion {
            lanes.lane(10, 0, 1);
            lanes.lane(11, 0, status);
        }
    }
}

/// A notification read that lv1 holds waiting for a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitingRead {
    /// The real address of CellGov's storage of the read's buffer. lv1
    /// stores its own real address of the buffer at +72 of the
    /// partition's open record. The two are equal for a real mode buffer.
    /// CellGov keeps an allocated region's pages in one range of storage.
    pub buffer: u64,
    /// The tag of the read's request, at +80 of the open record.
    pub tag: u8,
}

impl LaneValue for WaitingRead {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.buffer);
        lanes.lane(2, 0, u64::from(self.tag));
    }
}

/// A notification request that lv1 holds for the partition on the
/// storage bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotifyRequest {
    /// The tag that lv1 gave the request, below 16.
    pub tag: u8,
    /// The status with which lv1 completed the request, or `None` while
    /// the request waits.
    pub completion: Option<u64>,
}

impl LaneValue for NotifyRequest {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.tag));
        if let Some(status) = self.completion {
            lanes.lane(2, 0, 1);
            lanes.lane(3, 0, status);
        }
    }
}

/// The storage group's state.
///
/// The state holds these values:
/// - each notification request that lv1 holds for the partition;
/// - the event mask that lv1 stored in the partition's storage bus open;
/// - the id of each storage device that lv1 registered for the
///   partition;
/// - the number of storage devices that lv1 reported to the partition,
///   the index at +64 of its open record;
/// - the notification read that lv1 holds waiting for the partition;
/// - each device command that lv1 holds for the partition;
/// - each request that the disk holds for the partition;
/// - each sector that the partition wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StorageState {
    requests: BTreeMap<u8, NotifyRequest>,
    event_mask: Option<u64>,
    registered: BTreeSet<u64>,
    reported: u64,
    waiting: Option<WaitingRead>,
    commands: BTreeMap<(u64, u8), DeviceCommand>,
    disk_requests: BTreeMap<u8, StorageRequest>,
    written: WrittenSectors,
}

impl StorageState {
    /// Each notification request, in tag order.
    pub fn notify_requests(&self) -> impl Iterator<Item = NotifyRequest> + '_ {
        self.requests.values().copied()
    }

    /// The event mask of the partition's storage bus open, or `None` when
    /// lv1 stored no mask.
    pub fn notify_event_mask(&self) -> Option<u64> {
        self.event_mask
    }

    /// The id of each storage device that lv1 registered for the
    /// partition, ascending.
    pub fn registered_devices(&self) -> impl Iterator<Item = u64> + '_ {
        self.registered.iter().copied()
    }

    /// The number of storage devices that lv1 reported to the partition
    /// through notification reads.
    pub fn reported_devices(&self) -> u64 {
        self.reported
    }

    /// The notification read that lv1 holds waiting, or `None` when no
    /// read waits.
    pub fn waiting_read(&self) -> Option<WaitingRead> {
        self.waiting
    }

    /// The tags of the partition's notification requests, one bit for
    /// each tag.
    pub fn held_tags(&self) -> u16 {
        self.requests.keys().fold(0, |tags, &tag| {
            tags | 1u16.checked_shl(u32::from(tag)).unwrap_or(0)
        })
    }

    /// Each device command, in device and tag order.
    pub fn device_commands(&self) -> impl Iterator<Item = DeviceCommand> + '_ {
        self.commands.values().copied()
    }

    /// The tags of the commands of the storage device `device`, one bit
    /// for each tag.
    pub fn device_held_tags(&self, device: u64) -> u16 {
        self.commands
            .range((device, 0)..=(device, u8::MAX))
            .fold(0, |tags, (&(_, tag), _)| {
                tags | 1u16.checked_shl(u32::from(tag)).unwrap_or(0)
            })
    }

    /// The waiting command that the drive completes next, if any.
    pub fn next_device_command(&self) -> Option<DeviceCommand> {
        self.waiting_commands().min_by_key(|command| command.due)
    }

    /// The command that the drive completes at `tick`, if one is due.
    pub(crate) fn device_command_due(&self, tick: GuestTicks) -> Option<DeviceCommand> {
        self.next_device_command()
            .filter(|command| command.due <= tick)
    }

    /// The command that the drive starts when it completes `running`, if
    /// one waits.
    pub(super) fn command_behind(&self, running: &DeviceCommand) -> Option<DeviceCommand> {
        self.waiting_commands()
            .filter(|command| command.due > running.due)
            .min_by_key(|command| command.due)
    }

    /// The guest time at which the drive completes the last waiting command,
    /// or `None` when no command waits.
    pub(super) fn last_command_completion(&self) -> Option<GuestTicks> {
        self.waiting_commands().map(|command| command.due).max()
    }

    fn waiting_commands(&self) -> impl Iterator<Item = DeviceCommand> + '_ {
        self.device_commands()
            .filter(|command| command.completion.is_none())
    }

    /// The guest time of the next completion of the disk or the drive, or
    /// `None` when no request and no command waits.
    pub fn next_completion(&self) -> Option<GuestTicks> {
        let disk = self.next_disk_request().map(|request| request.due);
        let drive = self.next_device_command().map(|command| command.due);
        disk.into_iter().chain(drive).min()
    }

    /// The device id of each request and command that waits and is due by
    /// `tick`. An id can come more than once.
    pub(crate) fn devices_due(&self, tick: GuestTicks) -> impl Iterator<Item = u64> + '_ {
        let disk = self
            .waiting_disk_requests()
            .map(|request| (request.device, request.due));
        let drive = self
            .waiting_commands()
            .map(|command| (command.device, command.due));
        disk.chain(drive)
            .filter(move |&(_, due)| due <= tick)
            .map(|(device, _)| device)
    }

    /// Each request that the disk holds, in tag order.
    pub fn disk_requests(&self) -> impl Iterator<Item = StorageRequest> + '_ {
        self.disk_requests.values().copied()
    }

    /// The tags of the requests that the disk holds, one bit for each tag.
    /// The flash device's requests are among them.
    pub(crate) fn disk_held_tags(&self) -> u16 {
        self.disk_requests.keys().fold(0, |tags, &tag| {
            tags | 1u16.checked_shl(u32::from(tag)).unwrap_or(0)
        })
    }

    /// The lowest tag that no request of the disk holds, or `None` when
    /// requests hold every tag.
    pub(super) fn free_disk_tag(&self) -> Option<u8> {
        let held = self.disk_held_tags();
        (0..DEVICE_REQUEST_TAGS).find(|&tag| held & (1 << tag) == 0)
    }

    /// The waiting request that the disk completes next, if any.
    pub fn next_disk_request(&self) -> Option<StorageRequest> {
        self.waiting_disk_requests().min_by_key(|read| read.due)
    }

    /// The request that the disk completes at `tick`, if one is due and no
    /// command of the drive is due before it.
    pub(crate) fn disk_request_due(&self, tick: GuestTicks) -> Option<StorageRequest> {
        self.next_disk_request()
            .filter(|read| read.due <= tick && self.next_completion() == Some(read.due))
    }

    /// The request that the disk starts when it completes `running`, if one
    /// waits.
    pub(super) fn disk_request_behind(&self, running: &StorageRequest) -> Option<StorageRequest> {
        self.waiting_disk_requests()
            .filter(|request| request.due > running.due)
            .min_by_key(|request| request.due)
    }

    /// The guest time at which the disk completes the last waiting request,
    /// or `None` when no request waits.
    pub(super) fn last_completion(&self) -> Option<GuestTicks> {
        self.waiting_disk_requests().map(|read| read.due).max()
    }

    fn waiting_disk_requests(&self) -> impl Iterator<Item = StorageRequest> + '_ {
        self.disk_requests()
            .filter(|read| read.completion.is_none())
    }

    /// Each sector that the partition wrote and its bytes, ascending by
    /// place.
    pub fn written_sectors(&self) -> impl Iterator<Item = (SectorPlace, &[u8])> + '_ {
        self.written.iter()
    }

    /// The bytes that the partition last wrote to the sector at `place`, if
    /// it wrote the sector.
    pub(super) fn written_sector(&self, place: SectorPlace) -> Option<&[u8]> {
        self.written.get(place)
    }

    /// Applies `change` to the state.
    pub(crate) fn apply(&mut self, change: StorageChange) {
        match change {
            StorageChange::SectorWritten(place, bytes) => self.written.write(place, bytes),
            StorageChange::DeviceRequested(read) => {
                self.disk_requests.insert(read.tag, read);
            }
            StorageChange::DeviceRequestTaken(tag) => {
                self.disk_requests.remove(&tag);
            }
            StorageChange::DeviceCommandStarted(command) => {
                self.commands.insert((command.device, command.tag), command);
            }
            StorageChange::DeviceCommandTaken { device, tag } => {
                self.commands.remove(&(device, tag));
            }
            StorageChange::NotifyEventMaskSet(mask) => {
                self.event_mask = Some(mask);
            }
            StorageChange::NotifyRequested(request) => {
                self.requests.insert(request.tag, request);
            }
            StorageChange::NotifyRequestTaken(tag) => {
                self.requests.remove(&tag);
            }
            StorageChange::DeviceRegistered(device) => {
                self.registered.insert(device);
            }
            StorageChange::NotifyDeviceReported => {
                self.reported = self.reported.wrapping_add(1);
                self.waiting = None;
            }
            StorageChange::NotifyReadWaiting(read) => {
                self.waiting = Some(read);
            }
        }
    }

    /// The sum of the sync-state terms of the group's hashed surfaces.
    ///
    /// The default state gives 0.
    pub fn sync_term(&self) -> u128 {
        let requests = self.notify_requests().fold(0u128, |sum, request| {
            sum.wrapping_add(lanes::value_term(
                NOTIFY_REQUEST_SOURCE,
                u64::from(request.tag),
                &request,
            ))
        });
        let masked = self.event_mask.map_or(requests, |mask| {
            requests.wrapping_add(lanes::value_term(NOTIFY_EVENT_MASK_SOURCE, 0, &mask))
        });
        let registered = self.registered_devices().fold(masked, |sum, device| {
            sum.wrapping_add(lanes::value_term(REGISTERED_DEVICE_SOURCE, device, &device))
        });
        let reported = match self.reported {
            0 => registered,
            count => registered.wrapping_add(lanes::value_term(REPORTED_DEVICES_SOURCE, 0, &count)),
        };
        let waiting = self.waiting.map_or(reported, |read| {
            reported.wrapping_add(lanes::value_term(WAITING_READ_SOURCE, 0, &read))
        });
        let written = waiting.wrapping_add(self.written.sync_term());
        let requested = self.disk_requests().fold(written, |sum, read| {
            sum.wrapping_add(lanes::value_term(
                STORAGE_REQUEST_SOURCE,
                u64::from(read.tag),
                &read,
            ))
        });
        self.device_commands().fold(requested, |sum, command| {
            sum.wrapping_add(lanes::value_term(
                DEVICE_COMMAND_SOURCE,
                command.key(),
                &command,
            ))
        })
    }
}

/// A change to the storage group's state that an answer carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageChange {
    /// lv1 stored this event mask in the partition's storage bus open.
    NotifyEventMaskSet(u64),
    /// lv1 holds this notification request for the partition.
    NotifyRequested(NotifyRequest),
    /// lv1 gave the partition the completed request of this tag, and
    /// freed the tag.
    NotifyRequestTaken(u8),
    /// lv1 registered the storage device of this id for the partition,
    /// and wrote the device's repository nodes.
    DeviceRegistered(u64),
    /// lv1 reported the next storage device to the partition through a
    /// notification read. It raised the index at +64 of the open record,
    /// and stored 0 at +72, so no read waits.
    NotifyDeviceReported,
    /// lv1 holds this notification read waiting for a report.
    NotifyReadWaiting(WaitingRead),
    /// lv1 holds this command to the drive, in place of an earlier one of
    /// the tag. The command runs, waits behind another one, or is complete.
    DeviceCommandStarted(DeviceCommand),
    /// lv1 gave the partition the completed command of this device and tag,
    /// and freed the tag.
    DeviceCommandTaken {
        /// The device id on the storage bus.
        device: u64,
        /// The tag of the command.
        tag: u8,
    },
    /// The disk holds this request, in place of an earlier one of the tag.
    DeviceRequested(StorageRequest),
    /// lv1 gave the partition the completed disk request of this tag, and
    /// freed the tag.
    DeviceRequestTaken(u8),
    /// The disk wrote these bytes to the sector at this place, in place of
    /// its earlier bytes.
    SectorWritten(SectorPlace, Arc<[u8]>),
}

impl From<StorageChange> for StateChange {
    fn from(change: StorageChange) -> Self {
        StateChange::Storage(Box::new(change))
    }
}

#[cfg(test)]
#[path = "tests/notify_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/registered_device_hash_tests.rs"]
mod registered_device_hash_tests;

#[cfg(test)]
#[path = "tests/notify_read_hash_tests.rs"]
mod notify_read_hash_tests;

#[cfg(test)]
#[path = "tests/device_command_hash_tests.rs"]
mod device_command_hash_tests;

#[cfg(test)]
#[path = "tests/storage_request_hash_tests.rs"]
mod storage_request_hash_tests;

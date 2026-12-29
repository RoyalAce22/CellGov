//! The device bus group's registration, its state and the changes an
//! answer carries to it.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_mem::scheme::{HashedSurface, Stamp};
use cellgov_ps3_abi::lv1::device_bus::{dma_pool_device, opens_storage_bus, STORAGE_BUS};

use super::close;
use super::dma_free;
use super::dma_map::{self, DmaMapping};
use super::dma_pool::DmaBlock;
use super::dma_region::{self, DmaRegion};
use super::dma_unmap;
use super::io_segment::{self, IoSegment};
use super::io_segment_release;
use super::iopte::{self, IoPage, IoPageTableEntry};
use super::mmio_map::{self, MmioMapping};
use super::mmio_unmap;
use super::open::{self, OpenDevice, StorageBusOpen, StorageDeviceOpen};
use super::storage_pair::StoragePairs;
use crate::answer::UnmodelledError;
use crate::group::state::StateChange;
use crate::group::table::Group;

/// The device bus group's registration.
#[allow(
    clippy::single_range_in_vec_init,
    reason = "`lanes` is the list of the group's lane ranges, and this group has one range"
)]
pub(crate) const GROUP: Group = Group {
    name: "device_bus",
    hypercalls: &[
        open::HYPERCALLS,
        close::HYPERCALLS,
        dma_region::HYPERCALLS,
        dma_free::HYPERCALLS,
        dma_map::HYPERCALLS,
        dma_unmap::HYPERCALLS,
        io_segment::HYPERCALLS,
        io_segment_release::HYPERCALLS,
        iopte::HYPERCALLS,
        mmio_map::HYPERCALLS,
        mmio_unmap::HYPERCALLS,
    ],
    lanes: &[176..=191],
    hashed_surfaces: &[
        HashedSurface {
            name: "the devices that the partition opened",
            source: Some(OPEN_DEVICE_SOURCE),
            stamp: Stamp::Version(31),
        },
        HashedSurface {
            name: "the DMA regions that the partition allocated",
            source: Some(DMA_REGION_SOURCE),
            stamp: Stamp::Version(32),
        },
        HashedSurface {
            name: "the DMA mappings that lv1 made for the partition",
            source: Some(DMA_MAPPING_SOURCE),
            stamp: Stamp::Version(32),
        },
        HashedSurface {
            name: "the storage bus open that the partition holds",
            source: Some(STORAGE_BUS_OPEN_SOURCE),
            stamp: Stamp::Version(32),
        },
        HashedSurface {
            name: "the event receive port that lv1 connected to the storage bus",
            source: Some(STORAGE_BUS_PORT_SOURCE),
            stamp: Stamp::Version(33),
        },
        HashedSurface {
            name: "the storage devices that the partition opened",
            source: Some(STORAGE_DEVICE_OPEN_SOURCE),
            stamp: Stamp::Version(34),
        },
        HashedSurface {
            name: "the event receive ports that lv1 connected to the storage devices",
            source: Some(STORAGE_DEVICE_PORT_SOURCE),
            stamp: Stamp::Version(34),
        },
        HashedSurface {
            name: "the MMIO mappings that lv1 made for the partition",
            source: Some(MMIO_MAPPING_SOURCE),
            stamp: Stamp::Version(34),
        },
        HashedSurface {
            name: "the page shift of each MMIO mapping",
            source: Some(MMIO_PAGE_SHIFT_SOURCE),
            stamp: Stamp::Version(35),
        },
        HashedSurface {
            name: "the I/O segments that lv1 gave the partition",
            source: Some(IO_SEGMENT_SOURCE),
            stamp: Stamp::Version(49),
        },
        HashedSurface {
            name: "the I/O page table entries that lv1 wrote for the partition",
            source: Some(IO_PAGE_TABLE_SOURCE),
            stamp: Stamp::Version(49),
        },
        HashedSurface {
            name: "the blocks that hold the partition's DMA regions, in the order of lv1's list",
            source: Some(DMA_BLOCK_SOURCE),
            stamp: Stamp::Version(53),
        },
        HashedSurface {
            name: "the second regions that lv1 made beside the partition's storage regions",
            source: Some(STORAGE_PAIR_SOURCE),
            stamp: Stamp::Version(54),
        },
        HashedSurface {
            name: "the blocks that hold the second regions, in the order of lv1's list",
            source: Some(STORAGE_PAIR_BLOCK_SOURCE),
            stamp: Stamp::Version(54),
        },
    ],
};

/// The lane source of the open devices: one object for each open device,
/// keyed by its index in bus and device order.
pub(crate) const OPEN_DEVICE_SOURCE: u8 = 176;

/// The lane source of the DMA regions: one object for each region, keyed
/// by its index in bus, device and address order.
pub(crate) const DMA_REGION_SOURCE: u8 = 177;

/// The lane source of the DMA mappings: one object for each mapping,
/// keyed by its index in bus, device and bus address order.
pub(crate) const DMA_MAPPING_SOURCE: u8 = 178;

/// The lane source of the storage bus open: object 0 while the partition
/// holds the storage bus open.
pub(crate) const STORAGE_BUS_OPEN_SOURCE: u8 = 179;

/// The lane source of the event receive port that lv1 connected to the
/// storage bus: object 0, whose field 1 holds the port id.
pub(crate) const STORAGE_BUS_PORT_SOURCE: u8 = 180;

/// The lane source of the storage device opens: one object for each open
/// storage device, keyed by its index in device order.
pub(crate) const STORAGE_DEVICE_OPEN_SOURCE: u8 = 181;

/// The lane source of the event receive ports that lv1 connected to the
/// storage devices: one object for each connected device, keyed by its
/// index in device order.
pub(crate) const STORAGE_DEVICE_PORT_SOURCE: u8 = 182;

/// The lane source of the MMIO mappings: one object for each mapping,
/// keyed by its index in the order of [`DeviceBusState::mmio_mappings`].
pub(crate) const MMIO_MAPPING_SOURCE: u8 = 183;

/// The lane source of the page shifts of the MMIO mappings: one object
/// for each mapping, with the key of [`MMIO_MAPPING_SOURCE`].
pub(crate) const MMIO_PAGE_SHIFT_SOURCE: u8 = 184;

/// The lane source of the I/O segments: one object for each segment,
/// keyed by its index in segment order.
pub(crate) const IO_SEGMENT_SOURCE: u8 = 186;

/// The lane source of the I/O page table entries: one object for each
/// entry, keyed by its index in segment and page order.
pub(crate) const IO_PAGE_TABLE_SOURCE: u8 = 187;

/// The lane source of the DMA blocks: one object for each block, keyed by
/// its index in the order of [`DeviceBusState::dma_blocks`].
pub(crate) const DMA_BLOCK_SOURCE: u8 = 188;

/// The lane source of the second regions: one object for each second region,
/// keyed by its index in the device and address order of the first regions.
pub(crate) const STORAGE_PAIR_SOURCE: u8 = 189;

/// The lane source of the blocks of the second regions: one object for each
/// block, keyed by its index in the order of lv1's list.
pub(crate) const STORAGE_PAIR_BLOCK_SOURCE: u8 = 190;

/// The event receive port that lv1 connected to the partition's slot of
/// one storage device.
///
/// lv1 keeps the port at +16 of the slot's handle in the device object
/// [OFW-4.93 lv1 a:0x25554C-0x255570] [OFW-4.93 lv1 a:0x2BEDD4].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageDevicePort {
    /// The device id on the storage bus, from r4.
    pub device: u64,
    /// The port id, from r5.
    pub port: u64,
}

/// Fields 1 and 2: the device id and the port id.
impl LaneValue for StorageDevicePort {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.device);
        lanes.lane(2, 0, self.port);
    }
}

/// The device bus group's state.
///
/// The state holds these values:
/// - each device that the partition opened;
/// - each DMA region that lv1 gave the partition;
/// - each mapping that lv1 made in those regions;
/// - the storage bus open that the partition holds;
/// - the event receive port that lv1 connected to the storage bus;
/// - each storage device open that the partition holds;
/// - the event receive port that lv1 connected to each storage device;
/// - each mapping that lv1 made in an MMIO region for the partition;
/// - each block of lv1's address allocators that holds one of the DMA
///   regions, in the order of lv1's list;
/// - the second region that lv1 made beside each DMA region of a storage
///   device, and the blocks of the second regions;
/// - each I/O segment that lv1 gave the partition;
/// - each I/O page table entry that lv1 wrote for the partition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceBusState {
    io_segments: BTreeSet<IoSegment>,
    io_page_table: BTreeMap<IoPage, IoPageTableEntry>,
    open: BTreeSet<OpenDevice>,
    regions: BTreeSet<DmaRegion>,
    dma_blocks: Vec<DmaBlock>,
    storage_pairs: StoragePairs,
    mappings: BTreeSet<DmaMapping>,
    storage_bus: Option<StorageBusOpen>,
    storage_bus_port: Option<u64>,
    storage_devices: BTreeMap<u64, StorageDeviceOpen>,
    storage_device_ports: BTreeMap<u64, StorageDevicePort>,
    mmio_mappings: BTreeSet<MmioMapping>,
}

impl DeviceBusState {
    /// Each I/O segment of the partition, in segment order.
    pub fn io_segments(&self) -> impl Iterator<Item = IoSegment> + '_ {
        self.io_segments.iter().copied()
    }

    /// Whether the partition holds I/O segment `index`.
    pub fn holds_io_segment(&self, index: u64) -> bool {
        self.io_segments().any(|segment| segment.index == index)
    }

    /// Each I/O page table entry of the partition, in segment and page
    /// order.
    pub fn io_page_table(&self) -> impl Iterator<Item = IoPageTableEntry> + '_ {
        self.io_page_table.values().copied()
    }

    /// Each MMIO mapping, in bus, device, bus address, length and logical
    /// partition address order.
    pub fn mmio_mappings(&self) -> impl Iterator<Item = MmioMapping> + '_ {
        self.mmio_mappings.iter().copied()
    }

    /// The partition's first MMIO mapping of the region at `bus_address`
    /// of device `device` of bus `bus`, if any.
    ///
    /// A region can hold more than one mapping. The first mapping has the
    /// least length, then the least logical partition address.
    pub fn mmio_mapping(&self, bus: u64, device: u64, bus_address: u64) -> Option<MmioMapping> {
        self.mmio_mappings().find(|mapping| {
            mapping.bus == bus && mapping.device == device && mapping.bus_address == bus_address
        })
    }

    /// The port that lv1 connected to the partition's slot of storage
    /// device `device`, if any.
    pub fn storage_device_port(&self, device: u64) -> Option<StorageDevicePort> {
        self.storage_device_ports.get(&device).copied()
    }

    /// Each port that lv1 connected to a storage device, in device order.
    pub fn storage_device_ports(&self) -> impl Iterator<Item = StorageDevicePort> + '_ {
        self.storage_device_ports.values().copied()
    }

    /// The partition's open of storage device `device`, if any.
    pub fn storage_device_open(&self, device: u64) -> Option<StorageDeviceOpen> {
        self.storage_devices.get(&device).copied()
    }

    /// Each storage device open that the partition holds, in device order.
    pub fn storage_device_opens(&self) -> impl Iterator<Item = StorageDeviceOpen> + '_ {
        self.storage_devices.values().copied()
    }

    /// The storage bus open that the partition holds, if any.
    pub fn storage_bus_open(&self) -> Option<StorageBusOpen> {
        self.storage_bus
    }

    /// The id of the event receive port that lv1 connected to the
    /// partition's slot of the storage bus, or `None` when lv1 connected
    /// no port.
    pub fn storage_bus_port(&self) -> Option<u64> {
        self.storage_bus_port
    }

    /// Each open device, in bus and device order.
    pub fn open_devices(&self) -> impl Iterator<Item = OpenDevice> + '_ {
        self.open.iter().copied()
    }

    /// Whether the partition opened `device`.
    pub fn is_open(&self, device: OpenDevice) -> bool {
        self.open.contains(&device)
    }

    /// Each DMA region, in bus, device and address order.
    pub fn dma_regions(&self) -> impl Iterator<Item = DmaRegion> + '_ {
        self.regions.iter().copied()
    }

    /// Each DMA region of `device`, in address order.
    pub fn regions_of(&self, device: OpenDevice) -> impl Iterator<Item = DmaRegion> + '_ {
        self.dma_regions()
            .filter(move |region| region.bus == device.bus && region.device == device.device)
    }

    /// Each block that holds a DMA region of the partition, in bus and
    /// [`dma_pool_device`] order. The blocks of one allocator are in the order
    /// of lv1's list, the order in which lv1 made them.
    ///
    /// Facts: `lv1.device_bus.a_new_dma_block.9`.
    pub(crate) fn dma_blocks(&self) -> impl Iterator<Item = DmaBlock> + '_ {
        self.dma_blocks.iter().copied()
    }

    /// Each block of the allocator that serves `device`, in the order of
    /// lv1's list.
    pub(crate) fn dma_blocks_of(&self, device: OpenDevice) -> impl Iterator<Item = DmaBlock> + '_ {
        let pool = dma_pool_device(device.bus, device.device);
        self.dma_blocks()
            .filter(move |block| block.bus == device.bus && block.device == pool)
    }

    /// Each DMA region of the allocator that serves `device`, in address
    /// order.
    pub(super) fn pool_regions_of(&self, device: OpenDevice) -> Vec<DmaRegion> {
        let pool = dma_pool_device(device.bus, device.device);
        let mut regions: Vec<_> = self
            .dma_regions()
            .filter(|held| held.bus == device.bus && dma_pool_device(held.bus, held.device) == pool)
            .collect();
        regions.sort_by_key(|region| region.address);
        regions
    }

    /// Each DMA mapping of the table that serves `device`, in device and bus
    /// address order.
    pub(super) fn pool_mappings_of(
        &self,
        device: OpenDevice,
    ) -> impl Iterator<Item = DmaMapping> + '_ {
        let pool = dma_pool_device(device.bus, device.device);
        self.dma_mappings().filter(move |held| {
            held.bus == device.bus && dma_pool_device(held.bus, held.device) == pool
        })
    }

    /// Adds the block of `region` at the tail of its allocator's blocks,
    /// unless a block holds the region.
    fn add_dma_block(&mut self, region: &DmaRegion) {
        if self.dma_blocks().any(|block| block.holds(region)) {
            return;
        }
        let Some(made) = DmaBlock::made_for(region) else {
            return;
        };
        let tail = self
            .dma_blocks
            .partition_point(|block| (block.bus, block.device) <= (made.bus, made.device));
        self.dma_blocks.insert(tail, made);
    }

    /// Each DMA mapping, in bus, device and bus address order.
    pub fn dma_mappings(&self) -> impl Iterator<Item = DmaMapping> + '_ {
        self.mappings.iter().copied()
    }

    /// Each DMA mapping of `device`, in bus address order.
    pub fn mappings_of(&self, device: OpenDevice) -> impl Iterator<Item = DmaMapping> + '_ {
        self.dma_mappings()
            .filter(move |mapping| mapping.bus == device.bus && mapping.device == device.device)
    }

    /// Applies `change` to the state.
    pub(crate) fn apply(&mut self, change: DeviceBusChange) {
        match change {
            DeviceBusChange::IoSegmentAllocated(segment) => {
                self.io_segments.insert(segment);
            }
            DeviceBusChange::IoSegmentReleased(segment) => {
                self.io_segments.remove(&segment);
                self.io_page_table
                    .retain(|page, _| page.segment != segment.index);
            }
            DeviceBusChange::IoPageTableEntryWritten(entry) => {
                self.io_page_table.insert(entry.page, entry);
            }
            DeviceBusChange::IoPageTableEntryCleared(page) => {
                self.io_page_table.remove(&page);
            }
            DeviceBusChange::Opened(device) => {
                self.open.insert(device);
            }
            DeviceBusChange::DmaRegionAllocated(region) => {
                self.add_dma_block(&region);
                self.storage_pairs.add(&region);
                self.regions.insert(region);
            }
            DeviceBusChange::DmaRegionFreed(region) => {
                self.regions.remove(&region);
                self.release_dma_blocks();
            }
            DeviceBusChange::DmaRegionMapped(mapping) => {
                self.mappings.insert(mapping);
            }
            DeviceBusChange::DmaRegionUnmapped(mapping) => {
                self.mappings.remove(&mapping);
            }
            DeviceBusChange::StorageBusOpened(open) => {
                self.storage_bus = Some(open);
            }
            DeviceBusChange::StorageBusPortConnected(id) => {
                self.storage_bus_port = Some(id);
            }
            DeviceBusChange::StorageDeviceOpened(open) => {
                self.storage_devices.insert(open.device, open);
            }
            DeviceBusChange::StorageDevicePortConnected(port) => {
                self.storage_device_ports.insert(port.device, port);
            }
            DeviceBusChange::StorageBusPortDisconnected => {
                self.storage_bus_port = None;
            }
            DeviceBusChange::StorageDevicePortDisconnected(device) => {
                self.storage_device_ports.remove(&device);
            }
            DeviceBusChange::MmioRegionMapped(mapping) => {
                self.mmio_mappings.insert(mapping);
            }
            DeviceBusChange::MmioRegionUnmapped(mapping) => {
                self.mmio_mappings.remove(&mapping);
            }
            DeviceBusChange::Closed(device) => {
                self.open.remove(&device);
                self.mmio_mappings
                    .retain(|mapping| mapping.bus != device.bus || mapping.device != device.device);
                self.mappings
                    .retain(|mapping| mapping.bus != device.bus || mapping.device != device.device);
                self.regions
                    .retain(|region| region.bus != device.bus || region.device != device.device);
                self.release_dma_blocks();
                self.release_storage_slot(device);
            }
        }
    }

    /// Removes each block that holds no region, and the second region of each
    /// storage region that the partition no longer holds.
    fn release_dma_blocks(&mut self) {
        let regions = &self.regions;
        self.dma_blocks
            .retain(|block| regions.iter().any(|held| block.holds(held)));
        self.storage_pairs.keep(regions);
    }

    /// The bus address that lv1 gives the second region of a new storage
    /// region; see [`StoragePairs::address_of_next`].
    pub(super) fn storage_pair_address(
        &self,
        size: u64,
        page_shift: u64,
    ) -> Result<Option<u64>, UnmodelledError> {
        self.storage_pairs.address_of_next(size, page_shift)
    }

    /// Clears the port with the partition's storage slot so the next connect can reuse the slot.
    ///
    /// Facts: `topic:lv1.network.storage_connect`.
    fn release_storage_slot(&mut self, device: OpenDevice) {
        if opens_storage_bus(device.bus, device.device) {
            self.storage_bus = None;
            self.storage_bus_port = None;
            return;
        }
        if device.bus != STORAGE_BUS {
            return;
        }
        self.storage_devices.remove(&device.device);
        self.storage_device_ports.remove(&device.device);
    }

    /// The sum of the sync-state terms of the group's hashed surfaces.
    ///
    /// A state that holds no value adds no term.
    pub fn sync_term(&self) -> u128 {
        let io_segments = (0u64..)
            .zip(self.io_segments())
            .fold(0u128, |sum, (index, segment)| {
                sum.wrapping_add(lanes::value_term(IO_SEGMENT_SOURCE, index, &segment))
            });
        let io_page_table =
            (0u64..)
                .zip(self.io_page_table())
                .fold(io_segments, |sum, (index, entry)| {
                    sum.wrapping_add(lanes::value_term(IO_PAGE_TABLE_SOURCE, index, &entry))
                });
        let open = (0u64..)
            .zip(self.open_devices())
            .fold(io_page_table, |sum, (index, device)| {
                sum.wrapping_add(lanes::value_term(OPEN_DEVICE_SOURCE, index, &device))
            });
        let regions = (0u64..)
            .zip(self.dma_regions())
            .fold(open, |sum, (index, region)| {
                sum.wrapping_add(lanes::value_term(DMA_REGION_SOURCE, index, &region))
            });
        let blocks = (0u64..)
            .zip(self.dma_blocks())
            .fold(regions, |sum, (index, block)| {
                sum.wrapping_add(lanes::value_term(DMA_BLOCK_SOURCE, index, &block))
            });
        let pairs = (0u64..)
            .zip(self.storage_pairs.pairs())
            .fold(blocks, |sum, (index, pair)| {
                sum.wrapping_add(lanes::value_term(STORAGE_PAIR_SOURCE, index, &pair))
            });
        let pair_blocks =
            (0u64..)
                .zip(self.storage_pairs.blocks())
                .fold(pairs, |sum, (index, block)| {
                    sum.wrapping_add(lanes::value_term(STORAGE_PAIR_BLOCK_SOURCE, index, block))
                });
        let mappings =
            (0u64..)
                .zip(self.dma_mappings())
                .fold(pair_blocks, |sum, (index, mapping)| {
                    sum.wrapping_add(lanes::value_term(DMA_MAPPING_SOURCE, index, &mapping))
                });
        let storage_bus = self.storage_bus.map_or(mappings, |open| {
            mappings.wrapping_add(lanes::value_term(STORAGE_BUS_OPEN_SOURCE, 0, &open))
        });
        let storage_bus_port = self.storage_bus_port.map_or(storage_bus, |id| {
            storage_bus.wrapping_add(lanes::value_term(STORAGE_BUS_PORT_SOURCE, 0, &id))
        });
        let storage_devices = (0u64..).zip(self.storage_device_opens()).fold(
            storage_bus_port,
            |sum, (index, open)| {
                sum.wrapping_add(lanes::value_term(STORAGE_DEVICE_OPEN_SOURCE, index, &open))
            },
        );
        let storage_device_ports = (0u64..).zip(self.storage_device_ports()).fold(
            storage_devices,
            |sum, (index, port)| {
                sum.wrapping_add(lanes::value_term(STORAGE_DEVICE_PORT_SOURCE, index, &port))
            },
        );
        (0u64..)
            .zip(self.mmio_mappings())
            .fold(storage_device_ports, |sum, (index, mapping)| {
                sum.wrapping_add(lanes::value_term(MMIO_MAPPING_SOURCE, index, &mapping))
                    .wrapping_add(lanes::value_term(
                        MMIO_PAGE_SHIFT_SOURCE,
                        index,
                        &mapping.page_shift,
                    ))
            })
    }
}

/// A change to the device bus group's state that an answer carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceBusChange {
    /// lv1 gave the partition this I/O segment.
    IoSegmentAllocated(IoSegment),
    /// lv1 released this I/O segment of the partition. The change removes
    /// each I/O page table entry of the segment, which lv1 removed
    /// [OFW-4.93 lv1 a:0x2D5DF4-0x2D5F40].
    IoSegmentReleased(IoSegment),
    /// lv1 wrote this I/O page table entry for the partition, in place of
    /// the page's old entry.
    IoPageTableEntryWritten(IoPageTableEntry),
    /// lv1 cleared the I/O page table entry of this page.
    IoPageTableEntryCleared(IoPage),
    /// The call opened this device.
    Opened(OpenDevice),
    /// lv1 gave the partition this DMA region. When no block holds the
    /// region, the change adds a block at the tail of the allocator's blocks
    /// [OFW-4.93 lv1 a:0x22B268-0x22B278]. For a storage region, the change
    /// also adds its second region.
    DmaRegionAllocated(DmaRegion),
    /// lv1 freed this DMA region of the partition. When the region was the
    /// last one of its block, the change removes the block
    /// [OFW-4.93 lv1 a:0x22ABBC-0x22AC14] [OFW-4.93 lv1 a:0x22AC68-0x22AC98].
    /// For a storage region, the change also removes its second region.
    DmaRegionFreed(DmaRegion),
    /// lv1 made this DMA mapping for the partition.
    DmaRegionMapped(DmaMapping),
    /// lv1 removed this DMA mapping of the partition.
    DmaRegionUnmapped(DmaMapping),
    /// The call opened the storage bus.
    StorageBusOpened(StorageBusOpen),
    /// The call connected the event receive port with this id to the
    /// partition's slot of the storage bus.
    StorageBusPortConnected(u64),
    /// The call opened this storage device.
    StorageDeviceOpened(StorageDeviceOpen),
    /// The call connected this event receive port to the partition's slot
    /// of a storage device.
    StorageDevicePortConnected(StorageDevicePort),
    /// The call disconnected the event receive port of the partition's
    /// slot of the storage bus.
    StorageBusPortDisconnected,
    /// The call disconnected the event receive port of the partition's
    /// slot of the storage device with this id.
    StorageDevicePortDisconnected(u64),
    /// lv1 made this MMIO mapping for the partition.
    MmioRegionMapped(MmioMapping),
    /// lv1 removed this MMIO mapping of the partition.
    MmioRegionUnmapped(MmioMapping),
    /// The call closed this device. The change removes these values of
    /// the device:
    /// - each DMA mapping, which lv1 removed;
    /// - each DMA region, which lv1 freed, with the second region of a
    ///   storage region, and each block that then holds no region;
    /// - each MMIO mapping, which lv1 removed;
    /// - for a device of the storage bus, or the storage bus itself, the
    ///   partition's open and the port of its slot.
    Closed(OpenDevice),
}

impl From<DeviceBusChange> for StateChange {
    fn from(change: DeviceBusChange) -> Self {
        StateChange::DeviceBus(Box::new(change))
    }
}

#[cfg(test)]
#[path = "tests/open_device_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/dma_region_hash_tests.rs"]
mod dma_region_hash_tests;

#[cfg(test)]
#[path = "tests/dma_map_hash_tests.rs"]
mod dma_map_hash_tests;

#[cfg(test)]
#[path = "tests/storage_bus_open_hash_tests.rs"]
mod storage_bus_open_hash_tests;

#[cfg(test)]
#[path = "tests/storage_bus_port_hash_tests.rs"]
mod storage_bus_port_hash_tests;

#[cfg(test)]
#[path = "tests/storage_device_open_hash_tests.rs"]
mod storage_device_open_hash_tests;

#[cfg(test)]
#[path = "tests/storage_device_port_hash_tests.rs"]
mod storage_device_port_hash_tests;

#[cfg(test)]
#[path = "tests/mmio_map_hash_tests.rs"]
mod mmio_map_hash_tests;

#[cfg(test)]
#[path = "tests/mmio_page_shift_hash_tests.rs"]
mod mmio_page_shift_hash_tests;

#[cfg(test)]
#[path = "tests/storage_close_state_tests.rs"]
mod storage_close_state_tests;

#[cfg(test)]
#[path = "tests/dma_block_hash_tests.rs"]
mod dma_block_hash_tests;

#[cfg(test)]
#[path = "tests/io_segment_hash_tests.rs"]
mod io_segment_hash_tests;

#[cfg(test)]
#[path = "tests/iopte_hash_tests.rs"]
mod iopte_hash_tests;

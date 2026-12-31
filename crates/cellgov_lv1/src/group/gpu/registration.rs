//! The GPU group's registration, its state and the changes an answer
//! carries to it.

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_mem::scheme::{HashedSurface, Stamp};
use cellgov_ps3_abi::lv1::gpu::{GPU_FLIP_NONE, GPU_MEMORY_RESOURCES};
use cellgov_time::GuestTicks;

use super::attribute;
use super::context::{self, GpuContext};
use super::context_free;
use super::control::{GpuContextControl, GpuDisplayBuffer, GpuFifoSetup};
use super::device::{GpuCursor, GpuDevice, GpuHead, GpuTile, GpuZcull};
use super::device_map::{self, GpuDeviceRegion};
use super::device_unmap;
use super::display::GpuDisplay;
use super::display_event;
use super::display_frequency::{GpuDisplayFrequency, GpuEventSource};
use super::flip::{GpuFlipRecord, GpuFlips};
use super::gpu_attribute;
use super::info;
use super::interrupt;
use super::iomap;
use super::memory::{self, GpuMemoryAllocation};
use super::memory_free;
use super::mode_registers::GpuModeRegisters;
use super::open::{self, GpuOpen, GpuRegions};
use crate::group::device_bus::{IoPage, IoPageTableEntry, IoSegment};
use crate::group::state::StateChange;
use crate::group::table::Group;

/// The GPU group's registration.
#[allow(
    clippy::single_range_in_vec_init,
    reason = "`lanes` is the list of the group's lane ranges, and this group has one range"
)]
pub(crate) const GROUP: Group = Group {
    name: "gpu",
    hypercalls: &[
        open::HYPERCALLS,
        device_map::HYPERCALLS,
        device_unmap::HYPERCALLS,
        memory::HYPERCALLS,
        memory_free::HYPERCALLS,
        context::HYPERCALLS,
        context_free::HYPERCALLS,
        iomap::HYPERCALLS,
        attribute::HYPERCALLS,
        interrupt::HYPERCALLS,
        gpu_attribute::HYPERCALLS,
        info::HYPERCALLS,
    ],
    lanes: &[216..=231],
    hashed_surfaces: &[
        HashedSurface {
            name: "the GPU open that the partition holds",
            source: Some(GPU_OPEN_SOURCE),
            stamp: Stamp::Version(37),
        },
        HashedSurface {
            name: "the regions that the GPU open mapped",
            source: Some(GPU_REGIONS_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the GPU memory allocations",
            source: Some(GPU_MEMORY_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the GPU contexts",
            source: Some(GPU_CONTEXT_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the I/O segments of the GPU contexts",
            source: Some(GPU_IO_SEGMENT_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the I/O page table entries of the GPU contexts",
            source: Some(GPU_IO_PAGE_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the FIFO, flip status, display buffers and interrupt causes of the GPU contexts",
            source: Some(GPU_CONTROL_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the FIFO pause count and the display heads of the GPU",
            source: Some(GPU_DEVICE_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the tile regions of the GPU",
            source: Some(GPU_TILE_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the zcull regions of the GPU",
            source: Some(GPU_TILE_SOURCE),
            stamp: Stamp::Version(55),
        },
        HashedSurface {
            name: "the regions of the mapped GPU devices",
            source: Some(GPU_DEVICE_REGION_SOURCE),
            stamp: Stamp::Version(51),
        },
        HashedSurface {
            name: "the display settings of the GPU and the words of its registers from 0x88280",
            source: Some(GPU_DISPLAY_SOURCE),
            stamp: Stamp::Version(51),
        },
        HashedSurface {
            name: "the irq outlets of the GPU open and of the GPU contexts",
            source: Some(GPU_OUTLET_SOURCE),
            stamp: Stamp::Version(51),
        },
        HashedSurface {
            name: "the GPU registers that lv1 writes for the system modes of the GPU contexts",
            source: Some(GPU_MODE_REGISTERS_SOURCE),
            stamp: Stamp::Version(51),
        },
        HashedSurface {
            name: "the time of the next display event that the GPU's video mode gives",
            source: Some(GPU_DISPLAY_EVENT_SOURCE),
            stamp: Stamp::Version(51),
        },
        HashedSurface {
            name: "the flips of the GPU's display heads and the queued flips",
            source: Some(GPU_FLIP_SOURCE),
            stamp: Stamp::Version(51),
        },
        HashedSurface {
            name: "the frequencies of the GPU's display events and the clock that gives them",
            source: Some(GPU_DISPLAY_FREQUENCY_SOURCE),
            stamp: Stamp::Version(52),
        },
        HashedSurface {
            name: "the words of the audio device's register file",
            source: None,
            stamp: Stamp::Version(53),
        },
        HashedSurface {
            name: "the interrupt status and the transfer ends in the audio device's register file",
            source: None,
            stamp: Stamp::Version(55),
        },
    ],
};

/// The lane source of the GPU open: object 0 while the partition holds
/// the GPU open.
pub(crate) const GPU_OPEN_SOURCE: u8 = 216;

/// The lane source of the regions that the GPU open mapped: object 0
/// while the partition holds the GPU open.
pub(crate) const GPU_REGIONS_SOURCE: u8 = 217;

/// The lane source of the GPU memory allocations, one object per
/// allocation, keyed by its slot.
pub(crate) const GPU_MEMORY_SOURCE: u8 = 218;

/// The lane source of the GPU contexts, one object per context, keyed by
/// its slot.
pub(crate) const GPU_CONTEXT_SOURCE: u8 = 219;

/// The lane source of the I/O segments of the GPU contexts, one object
/// per segment, keyed by its index.
pub(crate) const GPU_IO_SEGMENT_SOURCE: u8 = 220;

/// The lane source of the I/O page table entries of the GPU contexts, one
/// object per entry, keyed by [`io_page_key`].
pub(crate) const GPU_IO_PAGE_SOURCE: u8 = 221;

/// The lane source of the state that `gpu_context_attribute` and
/// `gpu_context_intr` keep for the GPU contexts, one object per context,
/// keyed by its slot.
pub(crate) const GPU_CONTROL_SOURCE: u8 = 222;

/// The lane source of the state that the contexts share: object 0 while
/// the partition holds the GPU open.
pub(crate) const GPU_DEVICE_SOURCE: u8 = 223;

/// The lane source of the tile regions and of the zcull regions, one object
/// per region. The key of a tile region is the index of the GPU's register.
/// The key of a zcull region is that index plus [`FIRST_ZCULL_KEY`].
pub(crate) const GPU_TILE_SOURCE: u8 = 224;

/// The object key of the zcull region 0 in [`GPU_TILE_SOURCE`]. It is above
/// the key of each tile region.
const FIRST_ZCULL_KEY: u64 = 1 << 16;

const _: () = assert!(
    GPU_MEMORY_RESOURCES[attribute::TILE_SHARE].units as u64 <= FIRST_ZCULL_KEY,
    "a tile region has the object key of a zcull region"
);

/// The lane source of the regions of the mapped GPU devices, one object
/// per region, keyed by the number of the device.
pub(crate) const GPU_DEVICE_REGION_SOURCE: u8 = 225;

/// The lane source of the state that `gpu_attribute` changes: object 0
/// while the partition holds the GPU open.
pub(crate) const GPU_DISPLAY_SOURCE: u8 = 226;

/// The lane source of the irq outlets, one object per outlet, keyed by the
/// index that lv1's outlet function takes.
pub(crate) const GPU_OUTLET_SOURCE: u8 = 227;

/// The lane source of the registers that lv1 writes for the system modes of
/// the contexts: object 0 while they differ from their state at the open.
pub(crate) const GPU_MODE_REGISTERS_SOURCE: u8 = 228;

/// The lane source of the time of the next display event that the video mode
/// gives: object 0 while the state holds the time.
pub(crate) const GPU_DISPLAY_EVENT_SOURCE: u8 = 229;

/// The lane source of the flips: object 0 while they differ from their
/// state at the open.
pub(crate) const GPU_FLIP_SOURCE: u8 = 230;

/// The lane source of the frequencies of the display events: object 0 while
/// they differ from their state at the open.
pub(crate) const GPU_DISPLAY_FREQUENCY_SOURCE: u8 = 231;

/// The indices of the outlets of the GPU open, in the order that lv1
/// constructs them [OFW-4.93 lv1 a:0x21F5F0-0x21F618].
const OPEN_OUTLET_INDICES: [u64; 2] = [5, 4];

/// The index of the outlet of the context in slot 0. Each next slot has
/// the next index [OFW-4.93 lv1 a:0x213624-0x213638].
const FIRST_CONTEXT_OUTLET_INDEX: u64 = 7;

/// An irq outlet. Field 1 is its id.
struct OutletId(u64);

impl LaneValue for OutletId {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.0);
    }
}

/// The time of a display event. Field 1 is the time in ticks.
struct DisplayEventTime(GuestTicks);

impl LaneValue for DisplayEventTime {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.0.raw());
    }
}

/// The object key of the entry of `page`: the page's index in the
/// segment below 2^[`IO_PAGE_BITS`], and the segment's index above it.
fn io_page_key(page: IoPage) -> u64 {
    (page.segment << IO_PAGE_BITS) | page.page
}

/// The count of bits that hold the index of the smallest page of an I/O
/// segment, a page of 4 KB.
const IO_PAGE_BITS: u32 = 16;

/// The GPU group's state.
///
/// The state holds these values:
/// - the GPU open that the partition holds, with its regions;
/// - the region of each mapped GPU device;
/// - the partition's GPU memory allocations;
/// - the partition's GPU contexts;
/// - the I/O segments that lv1 made for the contexts, and each I/O page
///   table entry that lv1 wrote in those segments;
/// - what `gpu_context_attribute` changed, for each context and for the
///   GPU;
/// - what `gpu_attribute` changed for the GPU;
/// - the interrupt causes of each context;
/// - the ids of the irq outlets of the open and of each context;
/// - the registers that lv1 writes for the system modes of the contexts;
/// - the time of the next display event that the video mode gives;
/// - the frequencies of the display events, with the clock that can give
///   them;
/// - the flips of the display heads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GpuState {
    open: Option<(GpuOpen, GpuRegions)>,
    device_regions: BTreeMap<u64, GpuDeviceRegion>,
    device: Option<GpuDevice>,
    display: Option<GpuDisplay>,
    memory: BTreeMap<u32, GpuMemoryAllocation>,
    contexts: BTreeMap<u32, GpuContext>,
    controls: BTreeMap<u32, GpuContextControl>,
    io_segments: BTreeMap<u64, IoSegment>,
    io_page_table: BTreeMap<IoPage, IoPageTableEntry>,
    open_outlets: Option<[u64; 2]>,
    context_outlets: BTreeMap<u32, u64>,
    mode_registers: GpuModeRegisters,
    next_video_blank: Option<GuestTicks>,
    display_frequency: GpuDisplayFrequency,
    flips: GpuFlips,
}

impl GpuState {
    /// The GPU open that the partition holds, if any.
    pub fn gpu_open(&self) -> Option<GpuOpen> {
        self.open.map(|(open, _)| open)
    }

    /// The regions that the partition's GPU open mapped, or `None` while
    /// the partition holds no GPU open.
    pub fn regions(&self) -> Option<GpuRegions> {
        self.open.map(|(_, regions)| regions)
    }

    /// The regions of the mapped GPU devices, by the number of the device.
    pub fn device_regions(&self) -> &BTreeMap<u64, GpuDeviceRegion> {
        &self.device_regions
    }

    /// The partition's GPU memory allocations, by slot. The slot gives the
    /// memory handle; see [`cellgov_ps3_abi::lv1::gpu::gpu_memory_handle`].
    pub fn memory_allocations(&self) -> &BTreeMap<u32, GpuMemoryAllocation> {
        &self.memory
    }

    /// The partition's GPU contexts, by slot. The slot gives the context
    /// handle; see [`cellgov_ps3_abi::lv1::gpu::gpu_context_handle`].
    pub fn contexts(&self) -> &BTreeMap<u32, GpuContext> {
        &self.contexts
    }

    /// What `gpu_context_attribute` and `gpu_context_intr` keep for each
    /// context, by slot. Each slot of [`Self::contexts`] has an entry.
    pub fn controls(&self) -> &BTreeMap<u32, GpuContextControl> {
        &self.controls
    }

    /// The state that the contexts share, or `None` while the partition
    /// holds no GPU open.
    pub fn device(&self) -> Option<&GpuDevice> {
        self.device.as_ref()
    }

    /// The state that `gpu_attribute` changes, or `None` while the
    /// partition holds no GPU open.
    pub fn display(&self) -> Option<&GpuDisplay> {
        self.display.as_ref()
    }

    /// The I/O segments that lv1 made for the contexts, by index.
    ///
    /// Two contexts can name one segment; see
    /// [`cellgov_ps3_abi::lv1::gpu::gpu_context_io_window`]. The segment is
    /// then the one that lv1 made for the later context, and the first free
    /// of the two contexts releases it.
    pub fn io_segments(&self) -> &BTreeMap<u64, IoSegment> {
        &self.io_segments
    }

    /// The I/O page table entries that lv1 wrote in the segments of the
    /// contexts, by page.
    pub fn io_page_table(&self) -> &BTreeMap<IoPage, IoPageTableEntry> {
        &self.io_page_table
    }

    /// The ids of the two irq outlets of the GPU open, in the order that
    /// lv1 stores them in the region of device 1. The value is `None` while
    /// the partition holds no GPU open.
    ///
    /// Facts: `lv1.gpu.open_outlets.1`, `lv1.gpu.open_outlets.2`.
    pub fn open_outlets(&self) -> Option<[u64; 2]> {
        self.open_outlets
    }

    /// The id of the irq outlet of each context, by slot.
    pub fn context_outlets(&self) -> &BTreeMap<u32, u64> {
        &self.context_outlets
    }

    /// The registers that lv1 writes for the system modes of the contexts.
    pub fn mode_registers(&self) -> GpuModeRegisters {
        self.mode_registers
    }

    /// The guest time of the next display event. The value is `None` in these
    /// cases:
    /// - the partition holds no context, and no flip waits for an event;
    /// - a call turned the display events off;
    /// - guest time cannot reach the event.
    pub fn next_display_event(&self) -> Option<GuestTicks> {
        if !self.events_have_work(None) || !self.display_frequency.on {
            return None;
        }
        match self.display_frequency.source {
            GpuEventSource::VideoMode => self.next_video_blank,
            GpuEventSource::Clock(next) => next,
        }
    }

    /// Whether a display event can change the state: the partition holds a
    /// context, or the flip of a head other than `flipped` waits for the
    /// event. `flipped` is the head whose flip lv1 takes at the current event,
    /// or `None` outside an event.
    ///
    /// Facts: `lv1.gpu.flips.no_context`.
    pub(super) fn events_have_work(&self, flipped: Option<usize>) -> bool {
        let mut heads = self.flips.heads.iter().enumerate();
        !self.contexts.is_empty()
            || heads.any(|(head, flip)| Some(head) != flipped && flip.next != GPU_FLIP_NONE)
    }

    /// The guest time of the next display event that the video mode gives.
    /// While a clock gives the events, or no source does, the value stays and
    /// can be a time in the past.
    pub(super) fn next_video_blank(&self) -> Option<GuestTicks> {
        self.next_video_blank
    }

    /// The frequencies of the display events, and their source.
    pub fn display_frequency(&self) -> GpuDisplayFrequency {
        self.display_frequency
    }

    /// The flips of the display heads and the queued flips.
    pub fn flips(&self) -> &GpuFlips {
        &self.flips
    }

    /// The sync-state term of the flips. The flips at their state after an
    /// open add no term.
    fn flips_term(&self) -> u128 {
        if self.flips == GpuFlips::default() {
            return 0;
        }
        lanes::value_term(GPU_FLIP_SOURCE, 0, &self.flips)
    }

    /// The sync-state terms of the display events: the next one that the
    /// video mode gives, and the frequencies. The frequencies at their state
    /// after an open add no term.
    fn display_event_terms(&self) -> u128 {
        let blank = self.next_video_blank.map_or(0, |tick| {
            lanes::value_term(GPU_DISPLAY_EVENT_SOURCE, 0, &DisplayEventTime(tick))
        });
        if self.display_frequency == GpuDisplayFrequency::default() {
            return blank;
        }
        let frequency = lanes::value_term(GPU_DISPLAY_FREQUENCY_SOURCE, 0, &self.display_frequency);
        blank.wrapping_add(frequency)
    }

    /// The sync-state term of the registers that lv1 writes for the system
    /// modes. The registers at their state after an open add no term.
    fn mode_registers_term(&self) -> u128 {
        if self.mode_registers == GpuModeRegisters::default() {
            return 0;
        }
        lanes::value_term(GPU_MODE_REGISTERS_SOURCE, 0, &self.mode_registers)
    }

    /// The sync-state terms of the irq outlets.
    fn outlets_term(&self) -> u128 {
        let open = self.open_outlets.into_iter().flatten();
        let open = OPEN_OUTLET_INDICES.into_iter().zip(open);
        let contexts = self.context_outlets.iter();
        let contexts =
            contexts.map(|(&slot, &id)| (FIRST_CONTEXT_OUTLET_INDEX + u64::from(slot), id));
        open.chain(contexts).fold(0, |sum, (index, id)| {
            sum.wrapping_add(lanes::value_term(GPU_OUTLET_SOURCE, index, &OutletId(id)))
        })
    }

    /// Puts `segment` in place of the old segment of its index, if any.
    /// lv1 gives the new segment an empty page table.
    ///
    /// Facts: `topic:lv1.gpu.context_io_window`.
    fn make_io_segment(&mut self, segment: IoSegment) {
        self.io_page_table
            .retain(|page, _| page.segment != segment.index);
        self.io_segments.insert(segment.index, segment);
    }

    /// Releases the I/O segments of a context in slot `slot` with the
    /// system mode `system_mode`, with their page table entries.
    ///
    /// lv1 releases the segment that each index now holds, which can be the
    /// segment of another context. It stops at the first index that holds
    /// none.
    ///
    /// Facts: `topic:lv1.gpu.context_destructor`.
    fn release_io_segments(&mut self, slot: u32, system_mode: u64) {
        for segment in context::io_segments(slot, system_mode) {
            if self.io_segments.remove(&segment.index).is_none() {
                break;
            }
            self.io_page_table
                .retain(|page, _| page.segment != segment.index);
        }
    }

    /// Frees the memory allocation in slot `slot`; see
    /// [`GpuChange::MemoryFreed`].
    ///
    /// Facts: `topic:lv1.gpu.memory_free_function`.
    fn free_memory(&mut self, slot: u32) {
        let allocation = self.memory.remove(&slot);
        debug_assert!(
            allocation.is_some(),
            "a free of memory that the state does not hold"
        );
        if let (Some(allocation), Some(device)) = (allocation, &mut self.device) {
            let tiles = allocation.shares[attribute::TILE_SHARE];
            for index in tiles.first..tiles.first + tiles.units {
                device.tiles.insert(index, GpuTile::default());
            }
            let zculls = allocation.shares[attribute::ZCULL_SHARE];
            for index in zculls.first..zculls.first + zculls.units {
                device.zculls.insert(index, GpuZcull::default());
            }
        }
    }

    /// Frees the context in slot `slot`; see [`GpuChange::ContextFreed`].
    fn free_context(&mut self, slot: u32) {
        let context = self.contexts.remove(&slot);
        debug_assert!(
            context.is_some(),
            "a free of a context that the state does not hold"
        );
        let Some(context) = context else {
            return;
        };
        self.controls.remove(&slot);
        self.context_outlets.remove(&slot);
        self.mode_registers = self.mode_registers.without_context(context.system_mode);
        self.release_io_segments(slot, context.system_mode);
        self.flips.free_context(slot);
        if !self.events_have_work(None) {
            self.next_video_blank = None;
        }
        self.keep_unseen_blank();
        for head in self.device.iter_mut().flat_map(|device| &mut device.heads) {
            if head.cursor.owner == Some(slot) {
                head.cursor.owner = None;
                head.cursor.shown = false;
            }
        }
    }

    /// Takes a vertical blank as missed when the model keeps no time of the
    /// blanks and lv1 handles no display event at a blank.
    ///
    /// lv1 handles no event of an output that no head shows
    /// [OFW-4.93 lv1 a:0x224BE8-0x224C1C].
    fn keep_unseen_blank(&mut self) {
        let headless = self.display.is_some() && display_event::event_head(self).is_none();
        let unseen = headless || !self.display_frequency.video_mode_runs();
        if !self.events_have_work(None) && unseen {
            self.display_frequency.blank_missed = true;
        }
    }

    /// Applies `change` to the state.
    ///
    /// An answer of `gpu_device_unmap`, `gpu_memory_free`,
    /// `gpu_context_free`, `gpu_context_attribute`, `gpu_context_intr` or
    /// `gpu_attribute` names only an open, a mapped device, an allocation,
    /// a context and an index that the state holds. A change that names
    /// another one fails a debug assertion, and a release build drops it.
    pub(crate) fn apply(&mut self, change: GpuChange) {
        match change {
            GpuChange::Opened { open, regions } => {
                self.open = Some((open, regions));
                self.device = Some(GpuDevice::default());
                self.display = Some(GpuDisplay::default());
                self.mode_registers = GpuModeRegisters::default();
                self.display_frequency = GpuDisplayFrequency::default();
                self.flips = GpuFlips::default();
            }
            GpuChange::DeviceMapped { device, region } => {
                self.device_regions.insert(device, region);
            }
            GpuChange::DeviceUnmapped { device } => {
                let region = self.device_regions.remove(&device);
                debug_assert!(
                    region.is_some(),
                    "an unmap of a device that the state does not hold"
                );
            }
            GpuChange::MemoryAllocated { slot, allocation } => {
                self.memory.insert(slot, allocation);
            }
            GpuChange::MemoryFreed { slot } => self.free_memory(slot),
            GpuChange::ContextAllocated { slot, context } => {
                self.contexts.insert(slot, context);
                self.controls.insert(slot, GpuContextControl::default());
                self.mode_registers = self.mode_registers.with_context(context.system_mode);
                for segment in context::io_segments(slot, context.system_mode) {
                    self.make_io_segment(segment);
                }
            }
            GpuChange::ContextFreed { slot } => self.free_context(slot),
            GpuChange::OutletsOpened(ids) => self.open_outlets = Some(ids),
            GpuChange::ContextOutletConstructed { slot, outlet } => {
                self.context_outlets.insert(slot, outlet);
            }
            GpuChange::IoPageMapped(entry) => {
                self.io_page_table.insert(entry.page, entry);
            }
            GpuChange::IoPageCleared(page) => {
                self.io_page_table.remove(&page);
            }
            GpuChange::FifoSetUp { slot, fifo } => {
                let control = self.controls.get_mut(&slot);
                store(control.map(|control| &mut control.fifo), Some(fifo));
            }
            GpuChange::FlipStatusSet { slot, index, word } => {
                let control = self.controls.get_mut(&slot);
                store(
                    control.and_then(|control| control.flip_status.get_mut(index)),
                    word,
                );
            }
            GpuChange::DisplayBufferSet { slot, id, buffer } => {
                let control = self.controls.get_mut(&slot);
                store(
                    control.and_then(|control| control.display_buffers.get_mut(id)),
                    buffer,
                );
            }
            GpuChange::InterruptCausesSet { slot, causes } => {
                let control = self.controls.get_mut(&slot);
                store(control.map(|control| &mut control.interrupt_causes), causes);
            }
            GpuChange::DisplayEventDue(due) => self.next_video_blank = due,
            GpuChange::DisplayFrequencySet(frequency) => self.display_frequency = frequency,
            // The driver info block holds the only record of these values.
            GpuChange::DisplayEventCounted { .. } | GpuChange::FlipCompleted { .. } => {}
            // The reports hold the only record of a label.
            GpuChange::LabelSet { .. } => {}
            GpuChange::FlipsSet(flips) => self.flips = flips,
            GpuChange::FifoPausesSet(count) => {
                let device = self.device.as_mut();
                store(device.map(|device| &mut device.fifo_pauses), count);
            }
            GpuChange::FlipModeSet { head, mode } => {
                let outputs = self.display.as_ref().map(|display| &display.outputs);
                let output = outputs.and_then(|outputs| outputs.get(head));
                if let (Some(&output), Some(flip)) = (output, self.flips.heads.get_mut(head)) {
                    flip.timed_output = output;
                }
                store(self.head_mut(head).map(|head| &mut head.flip_mode), mode);
            }
            GpuChange::CursorSet { head, cursor } => {
                store(self.head_mut(head).map(|head| &mut head.cursor), cursor);
            }
            GpuChange::DisplaySet(display) => {
                store(self.display.as_mut(), display);
                self.keep_unseen_blank();
            }
            GpuChange::TileSet { index, tile } => {
                debug_assert!(self.device.is_some(), "a tile region with no GPU open");
                if let Some(device) = &mut self.device {
                    device.tiles.insert(index, tile);
                }
            }
            GpuChange::ZcullSet { index, zcull } => {
                debug_assert!(self.device.is_some(), "a zcull region with no GPU open");
                if let Some(device) = &mut self.device {
                    device.zculls.insert(index, zcull);
                }
            }
        }
    }

    fn head_mut(&mut self, head: usize) -> Option<&mut GpuHead> {
        self.device.as_mut()?.heads.get_mut(head)
    }

    /// The sum of the sync-state terms of the group's hashed surfaces. A
    /// state with no open adds no term.
    pub fn sync_term(&self) -> u128 {
        let open = self.open.map_or(0, |(open, regions)| {
            lanes::value_term(GPU_OPEN_SOURCE, 0, &open).wrapping_add(lanes::value_term(
                GPU_REGIONS_SOURCE,
                0,
                &regions,
            ))
        });
        let regions = self.device_regions.iter();
        let outlets = self
            .outlets_term()
            .wrapping_add(self.mode_registers_term())
            .wrapping_add(self.display_event_terms())
            .wrapping_add(self.flips_term());
        let regions = regions.fold(open.wrapping_add(outlets), |sum, (&device, region)| {
            sum.wrapping_add(lanes::value_term(GPU_DEVICE_REGION_SOURCE, device, region))
        });
        let memory = self
            .memory
            .iter()
            .fold(regions, |sum, (&slot, allocation)| {
                sum.wrapping_add(lanes::value_term(
                    GPU_MEMORY_SOURCE,
                    u64::from(slot),
                    allocation,
                ))
            });
        let contexts = self.contexts.iter().fold(memory, |sum, (&slot, context)| {
            sum.wrapping_add(lanes::value_term(
                GPU_CONTEXT_SOURCE,
                u64::from(slot),
                context,
            ))
        });
        let segments = self
            .io_segments
            .iter()
            .fold(contexts, |sum, (&index, segment)| {
                sum.wrapping_add(lanes::value_term(GPU_IO_SEGMENT_SOURCE, index, segment))
            });
        let pages = self
            .io_page_table
            .iter()
            .fold(segments, |sum, (&page, entry)| {
                sum.wrapping_add(lanes::value_term(
                    GPU_IO_PAGE_SOURCE,
                    io_page_key(page),
                    entry,
                ))
            });
        let controls = self.controls.iter().fold(pages, |sum, (&slot, control)| {
            sum.wrapping_add(lanes::value_term(
                GPU_CONTROL_SOURCE,
                u64::from(slot),
                control,
            ))
        });
        let display = self.display.as_ref().map_or(controls, |display| {
            controls.wrapping_add(lanes::value_term(GPU_DISPLAY_SOURCE, 0, display))
        });
        let Some(device) = &self.device else {
            return display;
        };
        let shared = lanes::value_term(GPU_DEVICE_SOURCE, 0, device);
        let tiles =
            device
                .tiles
                .iter()
                .fold(display.wrapping_add(shared), |sum, (&index, tile)| {
                    sum.wrapping_add(lanes::value_term(GPU_TILE_SOURCE, u64::from(index), tile))
                });
        device.zculls.iter().fold(tiles, |sum, (&index, zcull)| {
            let key = FIRST_ZCULL_KEY + u64::from(index);
            sum.wrapping_add(lanes::value_term(GPU_TILE_SOURCE, key, zcull))
        })
    }
}

/// Puts `value` in the part of the state that a change names, or drops it
/// when the state holds no such part.
fn store<T>(part: Option<&mut T>, value: T) {
    debug_assert!(
        part.is_some(),
        "a change of a part that the state does not hold"
    );
    if let Some(part) = part {
        *part = value;
    }
}

/// A change to the GPU group's state that an answer carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuChange {
    /// The call opened the GPU for the partition. The change also makes
    /// the shared state of the GPU.
    Opened {
        /// The open.
        open: GpuOpen,
        /// The regions that lv1 mapped for the open.
        regions: GpuRegions,
    },
    /// The call mapped a device of the GPU.
    DeviceMapped {
        /// The number of the device.
        device: u64,
        /// The region that lv1 made for the device.
        region: GpuDeviceRegion,
    },
    /// The call removed the region of a mapped device.
    DeviceUnmapped {
        /// The number of the device.
        device: u64,
    },
    /// The call allocated GPU memory.
    MemoryAllocated {
        /// The slot that the allocation took.
        slot: u32,
        /// The allocation.
        allocation: GpuMemoryAllocation,
    },
    /// The call freed a GPU memory allocation. The change also clears each
    /// tile region and each zcull region that the allocation held.
    MemoryFreed {
        /// The slot of the allocation.
        slot: u32,
    },
    /// The call allocated a GPU context. The change also makes the
    /// context's I/O segments, with no page mapped, and
    /// [`GpuState::mode_registers`] changes for the context's system mode.
    ContextAllocated {
        /// The slot that the context took.
        slot: u32,
        /// The context.
        context: GpuContext,
    },
    /// The call freed a GPU context. The change also releases the context's
    /// I/O segments with their mapped pages. It hides each cursor whose
    /// image the context set, and the cursor then has no owner. The state
    /// also loses the id of the context's irq outlet, and
    /// [`GpuState::mode_registers`] changes for the context's system mode.
    /// The change also takes the context's queued flips out of the queue. The
    /// free of the last context stops the display events when no flip waits for
    /// an event.
    ContextFreed {
        /// The slot of the context.
        slot: u32,
    },
    /// lv1 constructed the two irq outlets of the GPU open, with these ids.
    OutletsOpened([u64; 2]),
    /// lv1 constructed the irq outlet of a new context.
    ContextOutletConstructed {
        /// The slot of the context.
        slot: u32,
        /// The id of the outlet.
        outlet: u64,
    },
    /// lv1 wrote this I/O page table entry in a segment of a GPU context,
    /// in place of the page's old entry.
    IoPageMapped(IoPageTableEntry),
    /// lv1 cleared the I/O page table entry of this page of a segment of
    /// a GPU context.
    IoPageCleared(IoPage),
    /// The call started the FIFO of a context at new values.
    FifoSetUp {
        /// The slot of the context.
        slot: u32,
        /// The values.
        fifo: GpuFifoSetup,
    },
    /// The call wrote a flip status word of a context.
    FlipStatusSet {
        /// The slot of the context.
        slot: u32,
        /// The index of the word.
        index: usize,
        /// The new word.
        word: u32,
    },
    /// The call registered or removed a display buffer of a context.
    DisplayBufferSet {
        /// The slot of the context.
        slot: u32,
        /// The id of the buffer.
        id: usize,
        /// The buffer, or `None` when the call removed it.
        buffer: Option<GpuDisplayBuffer>,
    },
    /// The interrupt causes of a context changed.
    InterruptCausesSet {
        /// The slot of the context.
        slot: u32,
        /// The new causes, one bit for each cause.
        causes: u32,
    },
    /// The next display event that the video mode gives comes at this guest
    /// time. The value is `None` when guest time cannot reach the event, or
    /// when an event stops the display events.
    DisplayEventDue(Option<GuestTicks>),
    /// The frequencies, the source or the clock of the display events
    /// changed. The value is the state after the change.
    DisplayFrequencySet(GpuDisplayFrequency),
    /// lv1 counted a display event in the driver info block of a context.
    DisplayEventCounted {
        /// The slot of the context.
        slot: u32,
        /// The head of the event.
        head: usize,
        /// The count of events of the head after this one.
        count: u64,
        /// The time base at the event.
        time_base: u64,
    },
    /// The flips changed. The value is the state after the change.
    FlipsSet(GpuFlips),
    /// lv1 recorded a completed flip in the driver info block of a context,
    /// and cleared the label of the head.
    FlipCompleted {
        /// The slot of the context.
        slot: u32,
        /// The head of the flip.
        head: usize,
        /// What lv1 recorded.
        flip: GpuFlipRecord,
    },
    /// The call stored a word in a label of a context.
    LabelSet {
        /// The slot of the context.
        slot: u32,
        /// The index of the label, below 16.
        index: u32,
        /// The value of each of the four words of the label.
        value: u32,
    },
    /// The call paused or resumed the FIFO. The value is the new count of
    /// pauses that no resume matched.
    FifoPausesSet(u32),
    /// The call set the flip mode of a display head. lv1 also computes the
    /// length of the head's flip timer again, for the output that the head
    /// has at the call.
    FlipModeSet {
        /// The head.
        head: usize,
        /// The mode, from 1 to 4.
        mode: u32,
    },
    /// The call changed the hardware cursor of a display head.
    CursorSet {
        /// The head.
        head: usize,
        /// The cursor after the call.
        cursor: GpuCursor,
    },
    /// The call changed the display settings of the GPU or the words of its
    /// registers from 0x88280. The value is the state after the call.
    DisplaySet(GpuDisplay),
    /// The call set a tile region.
    TileSet {
        /// The index of the GPU's register.
        index: u32,
        /// The region.
        tile: GpuTile,
    },
    /// The call set a zcull region.
    ZcullSet {
        /// The index of the GPU's registers.
        index: u32,
        /// The region.
        zcull: GpuZcull,
    },
}

impl From<GpuChange> for StateChange {
    fn from(change: GpuChange) -> Self {
        StateChange::Gpu(Box::new(change))
    }
}

#[cfg(test)]
#[path = "tests/attribute_hash_tests.rs"]
mod attribute_hash_tests;

#[cfg(test)]
#[path = "tests/attribute_change_tests.rs"]
mod attribute_change_tests;

#[cfg(test)]
#[path = "tests/device_map_hash_tests.rs"]
mod device_map_hash_tests;

#[cfg(test)]
#[path = "tests/open_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/outlet_hash_tests.rs"]
mod outlet_hash_tests;

#[cfg(test)]
#[path = "tests/memory_hash_tests.rs"]
mod memory_hash_tests;

#[cfg(test)]
#[path = "tests/mode_registers_hash_tests.rs"]
mod mode_registers_hash_tests;

#[cfg(test)]
#[path = "tests/context_hash_tests.rs"]
mod context_hash_tests;

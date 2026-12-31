//! What `gpu_context_attribute` keeps for the GPU itself: the state that
//! all contexts of a GPU open share.

use std::collections::BTreeMap;

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::gpu::{
    gpu_cursor_position, GPU_CURSOR_FORMAT_AT_OPEN, GPU_FLIP_MODE_AT_OPEN, GPU_HEADS,
};

/// The hardware cursor of one display head. The default value is the
/// cursor after a GPU open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuCursor {
    /// The slot of the context that set the image, or `None` when no
    /// context set one or after a free of that context.
    pub owner: Option<u32>,
    /// The offset of the image in the local memory of the GPU.
    pub offset: u32,
    /// The position word; see [`gpu_cursor_position`].
    pub position: u32,
    /// The format, 1 or 2.
    pub format: u32,
    /// Whether the head shows the cursor.
    pub shown: bool,
}

impl GpuCursor {
    /// A hidden cursor with no image of a context, at `offset`.
    pub(super) const fn hidden(offset: u32) -> Self {
        Self {
            owner: None,
            offset,
            position: gpu_cursor_position(0, 0),
            format: GPU_CURSOR_FORMAT_AT_OPEN,
            shown: false,
        }
    }
}

impl Default for GpuCursor {
    fn default() -> Self {
        Self::hidden(0)
    }
}

/// One display head. The default value is the head after a GPU open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuHead {
    /// The flip mode, from 1 to 4.
    pub flip_mode: u32,
    /// The hardware cursor.
    pub cursor: GpuCursor,
}

impl Default for GpuHead {
    fn default() -> Self {
        Self {
            flip_mode: GPU_FLIP_MODE_AT_OPEN,
            cursor: GpuCursor::default(),
        }
    }
}

/// The register values of one tile region. The default value is the region
/// after a free of the memory allocation that held it: each register is 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuTile {
    /// The first step of the region in the high half, and the flags of the
    /// call in the low half. The region is off when bits 0 and 1 are 0.
    pub region: u32,
    /// The last step of the region in the high half.
    pub limit: u32,
    /// The bytes from one row to the next.
    pub pitch: u32,
    /// The format. A compressed format also holds the first and the last
    /// compression tag, which count from the start of the r4 resource of
    /// `gpu_memory_allocate`.
    pub format: u32,
}

/// Fields 1 to 4: the region, the limit, the pitch and the format.
impl LaneValue for GpuTile {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.region));
        lanes.lane(2, 0, u64::from(self.limit));
        lanes.lane(3, 0, u64::from(self.pitch));
        lanes.lane(4, 0, u64::from(self.format));
    }
}

/// The register values of one zcull region. The default value is the region
/// after a free of the memory allocation that held it: each register is 0.
///
/// Facts: `topic:lv1.gpu.tile`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuZcull {
    /// The high word of r6.
    pub region: u32,
    /// The low word of r6, which gives the size of the region.
    pub size: u32,
    /// Where the region starts in the r5 resource of `gpu_memory_allocate`.
    pub start: u32,
    /// Where [`Self::offset`] counts from: the start of the context's
    /// memory, or a word with the address of its I/O window.
    pub base: u32,
    /// The low word of r7.
    pub offset: u32,
    /// The high word and the low word of r8.
    pub status: [u32; 2],
}

/// Fields 1 to 6: the region, the size, the start, the base, the offset and
/// the two status words by their index.
impl LaneValue for GpuZcull {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.region));
        lanes.lane(2, 0, u64::from(self.size));
        lanes.lane(3, 0, u64::from(self.start));
        lanes.lane(4, 0, u64::from(self.base));
        lanes.lane(5, 0, u64::from(self.offset));
        lanes.lane(6, 0, u64::from(self.status[0]));
        lanes.lane(6, 1, u64::from(self.status[1]));
    }
}

/// The FIFO pause count `count` after one more pause. The count wraps at
/// 32 bits [OFW-4.93 lv1 a:0x21B354-0x21B360].
pub(super) const fn pause_fifo(count: u32) -> u32 {
    count.wrapping_add(1)
}

/// The FIFO pause count `count` after a resume, which keeps a count of 0
/// [OFW-4.93 lv1 a:0x21B714-0x21B734].
pub(super) const fn resume_fifo(count: u32) -> u32 {
    count.saturating_sub(1)
}

/// The FIFO pause count `count` after a pause and its resume.
///
/// The pause wraps a count of 2^32 - 1 to 0, and the resume then keeps 0.
/// Each other count stays the same.
pub(super) const fn pause_and_resume_fifo(count: u32) -> u32 {
    resume_fifo(pause_fifo(count))
}

/// The state that the contexts of one GPU open share. The default value
/// is the state after the open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GpuDevice {
    /// The count of FIFO pauses that no resume matched. The FIFO runs at a
    /// count of 0.
    pub fifo_pauses: u32,
    /// The display heads.
    pub heads: [GpuHead; GPU_HEADS],
    /// The tile regions that a call set or cleared, by the index of the
    /// GPU's register.
    pub tiles: BTreeMap<u32, GpuTile>,
    /// The zcull regions that a call set or cleared, by the index of the
    /// GPU's registers.
    pub zculls: BTreeMap<u32, GpuZcull>,
}

/// Field 1 is the pause count. Fields 2 to 7 hold the flip mode, and the
/// cursor's owner slot plus 1, offset, position, format and visibility, of
/// each head by its index. The tile regions and the zcull regions share a
/// lane source of their own.
impl LaneValue for GpuDevice {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.fifo_pauses));
        for (index, head) in (0..).zip(&self.heads) {
            let cursor = head.cursor;
            lanes.lane(2, index, u64::from(head.flip_mode));
            lanes.lane(3, index, cursor.owner.map_or(0, |slot| u64::from(slot) + 1));
            lanes.lane(4, index, u64::from(cursor.offset));
            lanes.lane(5, index, u64::from(cursor.position));
            lanes.lane(6, index, u64::from(cursor.format));
            lanes.lane(7, index, u64::from(cursor.shown));
        }
    }
}

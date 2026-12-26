//! What `gpu_context_attribute` and `gpu_context_intr` keep for one GPU
//! context.
//!
//! On the console, the FIFO values lie in the control registers of the
//! context. CellGov holds no storage for them, so this state is the one
//! record of those writes.
//!
//! The flip status words and the interrupt causes lie in the context's
//! driver info block. Each change of one also writes the word there. The
//! partition can store to that block. `gpu_context_attribute` merges the
//! flip status word that the block holds. `gpu_context_intr` takes the
//! causes from this state, and the model assumes that the partition does
//! not store to the cause word.

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::gpu::{GPU_DISPLAY_BUFFERS, GPU_FLIP_STATUS_WORDS};

/// The values that the last FIFO set-up of a context wrote in the control
/// registers of its channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuFifoSetup {
    /// The word at +0x40, `PUT`.
    pub put: u32,
    /// The word at +0x44, `GET`.
    pub get: u32,
    /// The word at +0x48, `REF`.
    pub reference: u32,
}

/// One display buffer that a context registered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuDisplayBuffer {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// The bytes from one row to the next.
    pub pitch: u32,
    /// The offset in the memory allocation of the context.
    pub offset: u32,
}

/// The state that `gpu_context_attribute` and `gpu_context_intr` change
/// for one context. The default value is the state of a new context.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GpuContextControl {
    /// The last FIFO set-up, or `None` before the first one.
    pub fifo: Option<GpuFifoSetup>,
    /// The flip status words that lv1 last wrote in the driver info block,
    /// by index.
    pub flip_status: [u32; GPU_FLIP_STATUS_WORDS],
    /// The registered display buffers, by id.
    pub display_buffers: [Option<GpuDisplayBuffer>; GPU_DISPLAY_BUFFERS],
    /// The interrupt causes that no `gpu_context_intr` took, one bit for
    /// each cause.
    ///
    /// Facts: `topic:lv1.gpu.interrupt_causes`.
    pub interrupt_causes: u32,
}

/// Fields 1 to 4 are the presence, `PUT`, `GET` and `REF` of the FIFO
/// set-up. Field 5 holds each flip status word by its index. Fields 6 to
/// 10 hold the presence, width, height, pitch and offset of each display
/// buffer by its id. Field 11 holds the interrupt causes.
impl LaneValue for GpuContextControl {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        if let Some(fifo) = self.fifo {
            lanes.lane(1, 0, 1);
            lanes.lane(2, 0, u64::from(fifo.put));
            lanes.lane(3, 0, u64::from(fifo.get));
            lanes.lane(4, 0, u64::from(fifo.reference));
        }
        for (index, &word) in (0..).zip(&self.flip_status) {
            lanes.lane(5, index, u64::from(word));
        }
        for (id, buffer) in (0..).zip(&self.display_buffers) {
            if let Some(buffer) = buffer {
                lanes.lane(6, id, 1);
                lanes.lane(7, id, u64::from(buffer.width));
                lanes.lane(8, id, u64::from(buffer.height));
                lanes.lane(9, id, u64::from(buffer.pitch));
                lanes.lane(10, id, u64::from(buffer.offset));
            }
        }
        lanes.lane(11, 0, u64::from(self.interrupt_causes));
    }
}

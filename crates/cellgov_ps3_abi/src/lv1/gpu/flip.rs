//! The flips of the display heads: what the two flip operations of
//! `gpu_context_attribute` take, how long a flip timer runs, and where lv1
//! records a completed flip.
//!
//! Facts: `topic:lv1.gpu.flips`.

use super::{GPU_FLIP_STATUS_WORDS, GPU_HEADS, GPU_VIDEO_MODE_1080P};
use crate::hw::ppu::CELL_PPU_TIMEBASE_HZ;
use crate::hw::rsx::{GCM_DRIVER_QUEUE, GCM_FLIP_HEAD};

/// The operation of `gpu_context_attribute` that flips a display head
/// [OFW-4.93 lv1 a:0x2110A0-0x2110EC] [OFW-4.93 lv1 a:0x224F80-0x2252A0].
pub const GPU_ATTRIBUTE_FLIP: u32 = 0x102;

/// The operation of `gpu_context_attribute` that queues a flip
/// [OFW-4.93 lv1 a:0x21152C-0x211540] [OFW-4.93 lv1 a:0x21392C-0x213994].
pub const GPU_ATTRIBUTE_QUEUE_FLIP: u32 = 0x103;

/// The operation of `gpu_context_attribute` whose function lv1 calls for
/// `method` of its own object, and the display head that lv1 gives it. The
/// value is `None` for a method that is no flip.
///
/// Facts: `lv1.gpu.flips.method`, `lv1.gpu.flips.method_flip`.
pub const fn gpu_flip_method(method: u16) -> Option<(u32, u32)> {
    // The two constants also hold the subchannel, from bit 13.
    const FLIP: u16 = GCM_FLIP_HEAD & 0x1FFC;
    const QUEUE: u16 = GCM_DRIVER_QUEUE & 0x1FFC;
    // [OFW-4.93 lv1 a:0x21C950] lv1 drops bit 12 of the method, so 0x1920 is a flip too.
    let method = method & !0x1000;
    let (operation, first, heads) = if method >= QUEUE {
        (GPU_ATTRIBUTE_QUEUE_FLIP, QUEUE, GPU_FLIP_STATUS_WORDS)
    } else if method >= FLIP {
        (GPU_ATTRIBUTE_FLIP, FLIP, GPU_HEADS)
    } else {
        return None;
    };
    let offset = method - first;
    if !offset.is_multiple_of(4) || offset as usize / 4 >= heads {
        return None;
    }
    Some((operation, offset as u32 / 4))
}

/// The bit of the r6 of [`GPU_ATTRIBUTE_FLIP`] that names a display buffer
/// in place of an offset. Bits 8 to 15 then hold the slot of the context
/// that registered the buffer, and bits 0 to 3 the buffer's id
/// [OFW-4.93 lv1 a:0x22502C-0x225050].
pub const GPU_FLIP_NAMES_BUFFER: u32 = 0x8000_0000;

/// The buffer id of a flip that names the queued buffer of the head
/// [OFW-4.93 lv1 a:0x212C8C-0x212CA0] [OFW-4.93 lv1 a:0x212CE0-0x212D20].
pub const GPU_FLIP_QUEUED_BUFFER: u32 = 15;

/// The offset, the buffer id or the context handle that lv1 holds when
/// there is none [OFW-4.93 lv1 a:0x223DD0-0x223DF0]
/// [OFW-4.93 lv1 a:0x213BD8-0x213BF4] [OFW-4.93 lv1 a:0x213B04-0x213B14].
pub const GPU_FLIP_NONE: u32 = u32::MAX;

/// The queued buffer id of a head after a free of the context that queued
/// it [OFW-4.93 lv1 a:0x215960-0x2159A4].
pub const GPU_FLIP_FREED_BUFFER: u32 = 0xFF;

/// The flip mode that shows a buffer at once and completes the flip when a
/// timer ends [OFW-4.93 lv1 a:0x2250D0-0x2250E0].
pub const GPU_FLIP_MODE_TIMER: u32 = 1;

/// The flip mode that completes a flip at the next display event
/// [OFW-4.93 lv1 a:0x2250E4-0x225134].
pub const GPU_FLIP_MODE_DISPLAY_EVENT: u32 = 2;

/// Whether lv1 sets a timer for a flip in the flip mode `mode`: it does so
/// in the modes 1 and 3 [OFW-4.93 lv1 a:0x224950-0x224960].
pub const fn gpu_flip_mode_sets_timer(mode: u32) -> bool {
    matches!(mode, 1 | 3)
}

/// The interrupt cause of a completed flip of head 0. The cause of head 1
/// is the next bit [OFW-4.93 lv1 a:0x224BB8-0x224BC4].
pub const GPU_CAUSE_FLIP_COMPLETE: u32 = 3;

/// The interrupt cause of a [`GPU_ATTRIBUTE_FLIP`] of head 0. The cause of
/// head 1 is the next bit [OFW-4.93 lv1 a:0x22506C-0x22507C].
pub const GPU_CAUSE_FLIP_REQUEST: u32 = 5;

/// The time base ticks of a flip timer for a head that shows
/// [`GPU_VIDEO_MODE_1080P`].
///
/// The time is two lines of a frame. lv1 computes it for 50 frames per
/// second in each video mode. It reads the count of lines from a GPU register
/// that holds the count less one, and it does not add the one.
///
/// Facts: `lv1.gpu.flips.timer_length`, `lv1.gpu.display_modes.totals`.
pub const GPU_FLIP_TIMER_TIME_BASE: u64 = {
    let register = GPU_VIDEO_MODE_1080P.frame_lines as u64 - 1;
    2 * (CELL_PPU_TIMEBASE_HZ / (register * 50))
};

/// The offset in the block of a head of the time base at the last completed
/// flip, a doubleword [OFW-4.93 lv1 a:0x224AF4].
pub const GPU_HEAD_FLIP_TIME: usize = 0x08;

/// The offset in the block of a head of four words
/// [OFW-4.93 lv1 a:0x224AD8-0x224AF8] [OFW-4.93 lv1 a:0x224B28].
///
/// The words are, in order:
///
/// 1. the offset of the last flip;
/// 2. the queued buffer id;
/// 3. the handle of the context that queued that buffer;
/// 4. the field of the frame.
pub const GPU_HEAD_FLIP_RECORD: usize = 0x14;

/// The size of the label of one head. The labels of the heads are the first
/// ones of a context's reports, and lv1 clears them when a flip completes.
///
/// Facts: `lv1.gpu.flips.label`.
pub const GPU_HEAD_LABEL_BYTES: usize = 16;

#[cfg(test)]
#[path = "tests/flip_tests.rs"]
mod tests;

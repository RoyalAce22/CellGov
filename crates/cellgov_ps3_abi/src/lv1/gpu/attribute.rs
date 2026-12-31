//! The operations of `gpu_context_attribute`, which r4 of the call
//! names.
//!
//! Some operations change one GPU context: its FIFO registers, its flip
//! status words and its display buffers. [`GPU_ATTRIBUTE_LABEL`] changes a
//! label of each context. The other operations change what the contexts
//! share, such as the FIFO pause count, the two display heads, the tile
//! regions and the zcull regions.
//!
//! Facts: `hcall:gpu_context_attribute`, `topic:lv1.gpu.attribute_operations`,
//! `topic:lv1.gpu.tile`.

use super::GPU_MEMORY_PARTITIONS;
use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NOT_IMPLEMENTED};

/// The handler of hypercall 225 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuContextAttributeHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_context_attribute` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_CONTEXT_ATTRIBUTE_HANDLERS: &[GpuContextAttributeHandler] =
    &[GpuContextAttributeHandler {
        firmware: "4.93",
        handler: 0x21_0ACC,
    }];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_context_attribute_handler(
    firmware: &str,
) -> Option<&'static GpuContextAttributeHandler> {
    GPU_CONTEXT_ATTRIBUTE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The operation that starts the FIFO of a context at new `PUT`, `GET` and
/// `REF` values [OFW-4.93 lv1 a:0x2152D0-0x215554].
pub const GPU_ATTRIBUTE_FIFO_SETUP: u32 = 0x1;

/// The operation that pauses the FIFO and raises the pause count
/// [OFW-4.93 lv1 a:0x21B354-0x21B414].
pub const GPU_ATTRIBUTE_FIFO_PAUSE: u32 = 0x2;

/// The operation that lowers the pause count and resumes the FIFO at a count
/// of 0 [OFW-4.93 lv1 a:0x21B704-0x21B734].
pub const GPU_ATTRIBUTE_FIFO_RESUME: u32 = 0x3;

/// The operation that calls an empty function
/// [OFW-4.93 lv1 a:0x2115CC] [OFW-4.93 lv1 a:0x222F28].
pub const GPU_ATTRIBUTE_NO_EFFECT: u32 = 0x100;

/// The operation that sets the flip mode of a head
/// [OFW-4.93 lv1 a:0x223510-0x22356C].
pub const GPU_ATTRIBUTE_FLIP_MODE: u32 = 0x101;

/// The operation that registers a display buffer of a context
/// [OFW-4.93 lv1 a:0x213CC4-0x213E28].
pub const GPU_ATTRIBUTE_DISPLAY_BUFFER: u32 = 0x104;

/// The operation that removes a display buffer of a context
/// [OFW-4.93 lv1 a:0x212D3C-0x212DB8].
pub const GPU_ATTRIBUTE_REMOVE_DISPLAY_BUFFER: u32 = 0x105;

/// The operation that clears bits of the GPU registers 0x1588 and 0x1590.
/// It holds the FIFO paused while it clears them
/// [OFW-4.93 lv1 a:0x21ACA8-0x21AD70].
pub const GPU_ATTRIBUTE_CLEAR_1588: u32 = 0x106;

/// The operation that couples the flips of the two display heads, or
/// uncouples them for an r5 of 0 [OFW-4.93 lv1 a:0x211494-0x2114A4]. The
/// operation [`GPU_DISPLAY_COUPLED`](super::GPU_DISPLAY_COUPLED) of
/// `gpu_attribute` calls the same function.
pub const GPU_ATTRIBUTE_COUPLED: u32 = 0x109;

/// The operation that masks and sets bits of a flip status word
/// [OFW-4.93 lv1 a:0x210FC8-0x210FF8].
pub const GPU_ATTRIBUTE_FLIP_STATUS: u32 = 0x10A;

/// The operation that sets one part of the hardware cursor of a head
/// [OFW-4.93 lv1 a:0x22427C-0x224370]. The r6 of the call names the part,
/// one of [`GPU_CURSOR_INIT`] to [`GPU_CURSOR_FORMAT`].
pub const GPU_ATTRIBUTE_CURSOR: u32 = 0x10B;

/// The operation that shows or hides the hardware cursor of a head
/// [OFW-4.93 lv1 a:0x223CB8-0x223DB4].
pub const GPU_ATTRIBUTE_CURSOR_SHOWN: u32 = 0x10C;

/// The operation that sets bit 0 of GPU register 0x400720 and returns 0
/// [OFW-4.93 lv1 a:0x2112B8-0x2112D4].
pub const GPU_ATTRIBUTE_SET_400720: u32 = 0x201;

/// The operation that sets a tile region
/// [OFW-4.93 lv1 a:0x216260-0x2165E8].
pub const GPU_ATTRIBUTE_TILE: u32 = 0x300;

/// The operation that sets a zcull region for a depth buffer in the local
/// memory [OFW-4.93 lv1 a:0x215FD0-0x216220].
pub const GPU_ATTRIBUTE_ZCULL: u32 = 0x301;

/// The operation that sets a zcull region for a depth buffer in the I/O
/// window of the context [OFW-4.93 lv1 a:0x215D70-0x215F90].
pub const GPU_ATTRIBUTE_ZCULL_MAIN_MEMORY: u32 = 0x302;

/// The operation that stores the low word of r6 in the four words of a label
/// of each context. The low word of r5 is the index of the label
/// [OFW-4.93 lv1 a:0x211164-0x211178] [OFW-4.93 lv1 a:0x21339C-0x2134E0].
pub const GPU_ATTRIBUTE_LABEL: u32 = 0x400;

/// The count of labels that [`GPU_ATTRIBUTE_LABEL`] can name
/// [OFW-4.93 lv1 a:0x2133A0] [OFW-4.93 lv1 a:0x2133D0-0x2133F0].
pub const GPU_ATTRIBUTE_LABELS: u32 = 16;

/// The operations that lv1 has and that [`crate::lv1::gpu`] gives no facts
/// for, ascending [OFW-4.93 lv1 a:0x210E10-0x2115D0].
pub const GPU_ATTRIBUTE_OTHER_OPERATIONS: [u32; 1] = [0x202];

/// Whether lv1 runs `operation` for an r3 that names no context
/// [OFW-4.93 lv1 a:0x210DD8-0x210DF4] [OFW-4.93 lv1 a:0x210F68-0x210F84]
/// [OFW-4.93 lv1 a:0x21105C-0x211070].
///
/// Some of these numbers name no operation. They get
/// [`GPU_CONTEXT_ATTRIBUTE_UNKNOWN_R3`] with or without a context.
pub const fn gpu_attribute_needs_no_context(operation: u32) -> bool {
    matches!(
        operation,
        0x2..=0x3 | 0x100..=0x101 | 0x106..=0x109 | 0x10C | 0x500..=0x501
    )
}

/// The r3 of `gpu_context_attribute` for a refused call at 4.93:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x210E80-0x210E88].
///
/// The handler refuses each call without a GPU open. It also refuses an r3
/// that names no context, unless [`gpu_attribute_needs_no_context`] is true
/// for r4. The other refusals come from the operations. For the two display
/// buffer operations, the handler returns 0 in place of the operation's r3
/// [OFW-4.93 lv1 a:0x211120-0x211140] [OFW-4.93 lv1 a:0x21131C-0x21132C].
pub const GPU_CONTEXT_ATTRIBUTE_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of `gpu_context_attribute` for an r4 that names no operation:
/// `LV1_NOT_IMPLEMENTED` (-20), zero-extended
/// [OFW-4.93 lv1 a:0x210FB8-0x210FC4].
pub const GPU_CONTEXT_ATTRIBUTE_UNKNOWN_R3: u64 = zero_extended(LV1_NOT_IMPLEMENTED);

/// The count of display heads [OFW-4.93 lv1 a:0x223510]
/// [OFW-4.93 lv1 a:0x223CCC] [OFW-4.93 lv1 a:0x2242C8].
pub const GPU_HEADS: usize = 2;

/// The flip mode of each head after a GPU open
/// [OFW-4.93 lv1 a:0x223DD4] [OFW-4.93 lv1 a:0x223E08-0x223E0C].
pub const GPU_FLIP_MODE_AT_OPEN: u32 = 2;

/// The greatest flip mode that lv1 takes. The least is 1
/// [OFW-4.93 lv1 a:0x223550-0x223558].
pub const GPU_FLIP_MODE_MAX: u32 = 4;

/// The count of flip status words of one context
/// [OFW-4.93 lv1 a:0x210FD4-0x210FD8].
///
/// The words are in the driver info block of the context, at
/// [`crate::lv2::rsx::driver_info::HEAD_FLIP_FLAGS_OFFSET`] plus the index
/// times [`crate::lv2::rsx::driver_info::HEAD_STRIDE`]. A new context has 0 in each word
/// [OFW-4.93 lv1 a:0x2147B0-0x2147D8].
pub const GPU_FLIP_STATUS_WORDS: usize = 8;

/// The count of display buffers that one context can hold
/// [OFW-4.93 lv1 a:0x213CC4].
pub const GPU_DISPLAY_BUFFERS: usize = 8;

/// The greatest width, and the greatest height, of a display buffer in
/// pixels [OFW-4.93 lv1 a:0x213D18-0x213D24].
pub const GPU_DISPLAY_BUFFER_SIDE_MAX: u32 = 0x1000;

/// The bytes of one pixel of a display buffer, for the check against the
/// size of the memory allocation [OFW-4.93 lv1 a:0x213D40-0x213D44].
pub const GPU_DISPLAY_BUFFER_PIXEL_BYTES: u32 = 4;

/// The cursor part that hides the cursor and gives the position and the
/// format their values from the GPU open
/// [OFW-4.93 lv1 a:0x223230-0x2233E4]. It moves the offset of the image to
/// the start of the context's memory allocation
/// [OFW-4.93 lv1 a:0x2244B8-0x224544].
pub const GPU_CURSOR_INIT: u64 = 1;

/// The cursor part that sets the offset of the image in the context's
/// memory allocation [OFW-4.93 lv1 a:0x2243A8-0x224470].
pub const GPU_CURSOR_OFFSET: u64 = 2;

/// The cursor part that sets the position
/// [OFW-4.93 lv1 a:0x224474-0x2244B4].
pub const GPU_CURSOR_POSITION: u64 = 3;

/// The cursor part that sets the format, 1 or 2
/// [OFW-4.93 lv1 a:0x2242FC-0x22435C] [OFW-4.93 lv1 a:0x224550-0x224598].
pub const GPU_CURSOR_FORMAT: u64 = 4;

/// The alignment of the offset of a cursor image
/// [OFW-4.93 lv1 a:0x224408-0x224414].
pub const GPU_CURSOR_ALIGNMENT: u32 = 0x800;

/// The size in bytes that a cursor image needs in the memory allocation
/// [OFW-4.93 lv1 a:0x224424-0x22442C].
pub const GPU_CURSOR_BYTES: u32 = 0x4000;

/// The cursor format after a GPU open and after [`GPU_CURSOR_INIT`]
/// [OFW-4.93 lv1 a:0x223368-0x22338C].
pub const GPU_CURSOR_FORMAT_AT_OPEN: u32 = 1;

/// The position word of a cursor, with y in the high half and x in the low
/// half. lv1 takes 1 in place of a `y` of 0
/// [OFW-4.93 lv1 a:0x224474-0x224490] [OFW-4.93 lv1 a:0x224548].
pub const fn gpu_cursor_position(x: u32, y: u32) -> u32 {
    let row = if y == 0 { 1 } else { y };
    (row << 16) | (x & 0xFFFF)
}

/// The r6 of [`GPU_ATTRIBUTE_CURSOR_SHOWN`] that shows the cursor
/// [OFW-4.93 lv1 a:0x223CEC-0x223CF8].
pub const GPU_CURSOR_SHOW: u64 = 1;

/// The r6 of [`GPU_ATTRIBUTE_CURSOR_SHOWN`] that hides the cursor
/// [OFW-4.93 lv1 a:0x223CF4-0x223CFC].
pub const GPU_CURSOR_HIDE: u64 = 2;

/// The bytes that one step of a tile bound stands for
/// [OFW-4.93 lv1 a:0x2162CC-0x2162D0].
pub const GPU_TILE_STEP: u32 = 0x1_0000;

/// The bit of a tile bound that names main memory in place of the local
/// memory [OFW-4.93 lv1 a:0x216260] [OFW-4.93 lv1 a:0x2162B8].
pub const GPU_TILE_MAIN_MEMORY: u32 = 0x8000_0000;

/// Whether the low word of r7 gives a tile region one of the compressed
/// formats, for which lv1 takes compression tags
/// [OFW-4.93 lv1 a:0x2163D8-0x216404].
pub const fn gpu_tile_is_compressed(format: u32) -> bool {
    matches!((format >> 26) & 0xF, 7 | 8 | 10 | 11 | 12)
}

/// The count of bits of one compression tag in the low word of r7. The
/// first tag is in the low bits, and the last tag is above it
/// [OFW-4.93 lv1 a:0x216630] [OFW-4.93 lv1 a:0x216664].
pub const GPU_COMPRESSION_TAG_BITS: u32 = 13;

/// The amount of the r4 resource of `gpu_memory_allocate` that one
/// compression tag stands for: 128 for each memory partition
/// [OFW-4.93 lv1 a:0x21664C-0x216654].
pub const GPU_COMPRESSION_TAG_STEP: u32 = 128 * GPU_MEMORY_PARTITIONS as u32;

/// The amount of the r5 resource of `gpu_memory_allocate` that a zcull
/// region takes. `size` is the low word of r6
/// [OFW-4.93 lv1 a:0x2160E8-0x2160FC] [OFW-4.93 lv1 a:0x215E30-0x215E44].
pub const fn gpu_zcull_amount(size: u32) -> u32 {
    ((size >> 6) & 0x7F) * (((size >> 22) & 0x7F) << 12)
}

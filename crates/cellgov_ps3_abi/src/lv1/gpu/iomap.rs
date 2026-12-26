//! The I/O window of a GPU context, and the facts of `gpu_context_iomap`,
//! which maps memory of the partition in that window.
//!
//! lv1 makes the window from I/O segments of I/O address space 0 when it
//! makes the context. The system mode of the context gives the count of
//! segments and the page size.
//!
//! Facts: `hcall:gpu_context_iomap`, `topic:lv1.gpu.context_io_window`,
//! `lv1.gpu.context_side_effects.1`, `lv1.gpu.context_side_effects.6`.

use crate::lv1::device_bus::{io_segment_address, IOPTE_PP_MASK, IO_SEGMENT_SHIFT};
use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE};

/// The handler of hypercall 221 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuContextIomapHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_context_iomap` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_CONTEXT_IOMAP_HANDLERS: &[GpuContextIomapHandler] = &[GpuContextIomapHandler {
    firmware: "4.93",
    handler: 0x20D060,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_context_iomap_handler(firmware: &str) -> Option<&'static GpuContextIomapHandler> {
    GPU_CONTEXT_IOMAP_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The bit of the system mode that gives a context pages of 64 KB in
/// place of 1 MB [OFW-4.93 lv1 a:0x214EC0-0x214F20].
pub const GPU_CONTEXT_SMALL_IO_PAGES: u64 = 0x2;

/// The bit of the system mode that gives a context an I/O window of 512 MB
/// in place of 256 MB [OFW-4.93 lv1 a:0x214CD4-0x214CF0].
pub const GPU_CONTEXT_WIDE_IO_WINDOW: u64 = 0x400;

/// The first I/O segment of the GPU contexts
/// [OFW-4.93 lv1 a:0x214DAC-0x214DD8].
pub const GPU_IO_SEGMENT_FIRST: u64 = 8;

/// The bus addresses that one GPU context can map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuIoWindow {
    /// The bus address of offset 0.
    pub address: u64,
    /// The size in bytes.
    pub size: u64,
}

/// The I/O window of the context in slot `slot` with the system mode
/// `system_mode`.
///
/// The windows of two contexts can overlap when only one of them has the
/// mode bit [`GPU_CONTEXT_WIDE_IO_WINDOW`].
pub const fn gpu_context_io_window(slot: u32, system_mode: u64) -> GpuIoWindow {
    let segments = if system_mode & GPU_CONTEXT_WIDE_IO_WINDOW != 0 {
        2
    } else {
        1
    };
    GpuIoWindow {
        address: io_segment_address(GPU_IO_SEGMENT_FIRST + segments * slot as u64),
        size: segments << IO_SEGMENT_SHIFT,
    }
}

/// The base-2 logarithm of the page size in the I/O window of a context
/// with the system mode `system_mode`.
pub const fn gpu_context_io_page_shift(system_mode: u64) -> u64 {
    if system_mode & GPU_CONTEXT_SMALL_IO_PAGES != 0 {
        16
    } else {
        20
    }
}

/// The IOPTE flags that lv1 uses for a `gpu_context_iomap` with an r7 of
/// 0: both page protection bits and bit 2
/// [OFW-4.93 lv1 a:0x213AA4-0x213AA8].
pub const GPU_CONTEXT_IOMAP_DEFAULT_FLAGS: u64 = IOPTE_PP_MASK | (1 << 61);

/// The r3 of `gpu_context_iomap` for each failure at 4.93:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x20D36C-0x20D374] [OFW-4.93 lv1 a:0x213A70-0x213A8C].
///
/// The failures are:
/// - the partition holds no GPU open, or r3 names none of its contexts;
/// - the offset, the memory address or the size is not a multiple of the
///   context's page size;
/// - the offset plus the size is above the size of the I/O window;
/// - lv1's IOPTE write function refuses a page.
pub const GPU_CONTEXT_IOMAP_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The ID in the microtest suite of the console capture of the mappings
/// that a game's own GPU context takes and refuses.
///
/// The probe sends LV2 syscall 672, and the kernel sends the offset and
/// the flags of that call to `gpu_context_iomap`.
pub const GPU_CONTEXT_IOMAP_CAPTURE: &str = "lv2_rsx_context_iomap";

/// The ID in the microtest suite of the same console capture for a game's
/// context with the mode bit [`GPU_CONTEXT_WIDE_IO_WINDOW`].
pub const GPU_CONTEXT_IOMAP_WIDE_CAPTURE: &str = "lv2_rsx_context_iomap_512mb";

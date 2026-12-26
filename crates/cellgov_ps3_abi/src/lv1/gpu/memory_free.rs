//! The call that frees an allocation of GPU local memory.
//!
//! Facts: `hcall:gpu_memory_free`.

use crate::lv1::status::{zero_extended, LV1_BUSY, LV1_ILLEGAL_PARAMETER_VALUE};

/// The handler of hypercall 216 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuMemoryFreeHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_memory_free` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_MEMORY_FREE_HANDLERS: &[GpuMemoryFreeHandler] = &[GpuMemoryFreeHandler {
    firmware: "4.93",
    handler: 0x20_F174,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_memory_free_handler(firmware: &str) -> Option<&'static GpuMemoryFreeHandler> {
    GPU_MEMORY_FREE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `gpu_memory_free` when the partition holds no GPU open or r3
/// of the call names no allocation: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// zero-extended [OFW-4.93 lv1 a:0x20F408-0x20F410].
pub const GPU_MEMORY_FREE_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of `gpu_memory_free` when a GPU context uses the allocation:
/// `LV1_BUSY` (-9), zero-extended [OFW-4.93 lv1 a:0x20F3F8-0x20F400].
pub const GPU_MEMORY_FREE_IN_USE_R3: u64 = zero_extended(LV1_BUSY);

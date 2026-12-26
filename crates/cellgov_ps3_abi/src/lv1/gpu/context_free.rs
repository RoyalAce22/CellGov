//! The call that frees a GPU context.
//!
//! Facts: `hcall:gpu_context_free`.

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE};

/// The handler of hypercall 218 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuContextFreeHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_context_free` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_CONTEXT_FREE_HANDLERS: &[GpuContextFreeHandler] = &[GpuContextFreeHandler {
    firmware: "4.93",
    handler: 0x20_FD78,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_context_free_handler(firmware: &str) -> Option<&'static GpuContextFreeHandler> {
    GPU_CONTEXT_FREE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `gpu_context_free` when the partition holds no GPU open or
/// r3 of the call names no context: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// zero-extended [OFW-4.93 lv1 a:0x21005C-0x210064].
pub const GPU_CONTEXT_FREE_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

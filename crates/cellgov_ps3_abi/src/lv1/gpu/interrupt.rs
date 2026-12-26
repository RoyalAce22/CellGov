//! The call that gives and clears the interrupt causes of a GPU context.
//!
//! lv1 keeps the causes in one word of the context's driver info block.
//! Each bit is one cause.
//!
//! Facts: `hcall:gpu_context_intr`, `topic:lv1.gpu.interrupt_causes`.

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE};

/// The handler of hypercall 227 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuContextIntrHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_context_intr` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_CONTEXT_INTR_HANDLERS: &[GpuContextIntrHandler] = &[GpuContextIntrHandler {
    firmware: "4.93",
    handler: 0x20_CB08,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_context_intr_handler(firmware: &str) -> Option<&'static GpuContextIntrHandler> {
    GPU_CONTEXT_INTR_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `gpu_context_intr` when the partition holds no GPU open or
/// r3 of the call names no context: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// zero-extended [OFW-4.93 lv1 a:0x20CD3C-0x20CD44].
pub const GPU_CONTEXT_INTR_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

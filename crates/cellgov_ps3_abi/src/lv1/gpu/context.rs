//! The GPU contexts that lv1 gives a partition through
//! `gpu_context_allocate`.
//!
//! A context takes the first free slot. Slot `n` has unit `n` of each of
//! these resources, because lv1 takes and gives back one unit of each
//! with a context:
//! - a channel, whose control registers lie in the register area of the
//!   GPU open;
//! - a driver info block in lv1's area of the GPU open;
//! - a block of reports in the kept area of the GPU open.
//!
//! Facts: `hcall:gpu_context_allocate`, `topic:lv1.gpu.context_resources`.

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_RESOURCE_SHORTAGE};

/// The handler of hypercall 217 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuContextAllocateHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_context_allocate` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_CONTEXT_ALLOCATE_HANDLERS: &[GpuContextAllocateHandler] =
    &[GpuContextAllocateHandler {
        firmware: "4.93",
        handler: 0x20F5BC,
    }];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_context_allocate_handler(firmware: &str) -> Option<&'static GpuContextAllocateHandler> {
    GPU_CONTEXT_ALLOCATE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The count of contexts that one GPU open can hold
/// [OFW-4.93 lv1 a:0x20F9E0-0x20FA18].
pub const GPU_CONTEXT_SLOTS: u32 = 3;

/// The size of the control registers of one channel
/// [OFW-4.93 lv1 a:0x21B5E4-0x21B5F0].
pub const GPU_DMA_CONTROL_BYTES: u64 = 0x1000;

/// The size of the driver info block of one context
/// [OFW-4.93 lv1 a:0x212C80].
pub const GPU_DRIVER_INFO_BYTES: u64 = 0x4000;

/// The size of the reports of one context, which `gpu_context_allocate`
/// returns in r8 [OFW-4.93 lv1 a:0x211B70-0x211B90].
pub const GPU_REPORTS_BYTES: u64 = 0x1_0000;

/// The context handle that `gpu_context_allocate` returns in r4 for the
/// context in slot `slot` [OFW-4.93 lv1 a:0x214EC8-0x214ED8].
pub const fn gpu_context_handle(slot: u32) -> u64 {
    (slot ^ GPU_CONTEXT_HANDLE_WORD) as u64
}

/// The word that a context handle combines with its slot.
const GPU_CONTEXT_HANDLE_WORD: u32 = 0x5555_5555;

/// The slot that the low word of `handle` names, which can be above the
/// last slot [OFW-4.93 lv1 a:0x20D358-0x20D360].
///
/// lv1 compares only the low word.
pub const fn gpu_context_handle_slot(handle: u64) -> u32 {
    handle as u32 ^ GPU_CONTEXT_HANDLE_WORD
}

/// The r3 of `gpu_context_allocate` when the partition holds no GPU open
/// or the memory handle names no allocation:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x20F860-0x20F868].
pub const GPU_CONTEXT_ALLOCATE_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of `gpu_context_allocate` when each of the
/// [`GPU_CONTEXT_SLOTS`] holds a context: `LV1_RESOURCE_SHORTAGE` (-2),
/// sign-extended [OFW-4.93 lv1 a:0x20FA0C].
pub const GPU_CONTEXT_ALLOCATE_FULL_R3: u64 = LV1_RESOURCE_SHORTAGE as u64;

/// The ID in the microtest suite of the console capture of the 4.93
/// kernel's GPU context records.
///
/// Each record holds the inputs of one `gpu_context_allocate` call and
/// r4 to r8 of lv1's answer.
pub const GPU_CONTEXT_CAPTURE: &str = "lv2_gpu_context_records";

//! Records the lv1 handler and refusal codes for `gpu_open`.
//! On the open path, lv1 stores the partition word as the owner before it checks the slot.
//! A slot refusal can therefore leave the owner word set.
//!
//! Facts: `hcall:gpu_open`, `topic:lv1.gpu.open_function`, `topic:lv1.gpu.gpu_object_table`,
//! `topic:lv1.gpu.gpu_state_word`, `topic:lv1.gpu.4_93_kernel_s_calls_of_gpu_open`.

use crate::lv1::status::{zero_extended, LV1_BUSY, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The handler of hypercall 210 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuOpenHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_open` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 210 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const GPU_OPEN_HANDLERS: &[GpuOpenHandler] = &[GpuOpenHandler {
    firmware: "4.93",
    handler: 0x20E908,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_open_handler(firmware: &str) -> Option<&'static GpuOpenHandler> {
    GPU_OPEN_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The greatest `sys.boot.gos` value that the handler takes
/// [OFW-4.93 lv1 a:0x20E964].
pub const GPU_OPEN_BOOT_MODE_MAX: u64 = 3;

/// The r3 of `gpu_open` for a `sys.boot.gos` value above
/// [`GPU_OPEN_BOOT_MODE_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// zero-extended [OFW-4.93 lv1 a:0x20EC24-0x20EC30].
pub const GPU_OPEN_BOOT_MODE_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The least `sys.lv1.rsxenable` value that the open function takes
/// [OFW-4.93 lv1 a:0x20C590-0x20C594].
pub const GPU_OPEN_RSX_ENABLE_MIN: u64 = 2;

/// The r3 for a `sys.lv1.rsxenable` value below
/// [`GPU_OPEN_RSX_ENABLE_MIN`]: `LV1_NO_ENTRY` (-6), zero-extended
/// [OFW-4.93 lv1 a:0x20C69C-0x20C6A4].
///
/// The handler returns it only when the first-open byte is clear.
///
/// Facts: `topic:lv1.gpu.open_function`.
pub const GPU_OPEN_DISABLED_R3: u64 = zero_extended(LV1_NO_ENTRY);

/// The value of the GPU owner word while no partition holds the GPU open.
///
/// The open function compares the word with it [OFW-4.93 lv1 a:0x20C5B8].
///
/// Facts: `topic:lv1.gpu.open_function`.
pub const GPU_NO_OWNER: u32 = 255;

/// The r3 when a partition holds the GPU open: `LV1_BUSY` (-9),
/// zero-extended [OFW-4.93 lv1 a:0x20C68C-0x20C694].
pub const GPU_OPEN_BUSY_R3: u64 = zero_extended(LV1_BUSY);

/// The number of slots in lv1's GPU object table.
///
/// The open function takes a partition word of 15 or less
/// [OFW-4.93 lv1 a:0x20C5C0-0x20C5C8].
///
/// Facts: `topic:lv1.gpu.gpu_object_table`.
pub const GPU_SLOTS: u64 = 16;

/// The r3 for a partition word not below [`GPU_SLOTS`], or for a slot that
/// holds an object: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x20C5E0-0x20C5E8].
pub const GPU_OPEN_SLOT_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

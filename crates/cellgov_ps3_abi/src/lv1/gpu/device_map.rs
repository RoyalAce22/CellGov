//! The parts of the GPU that lv1 maps in a partition through
//! `gpu_device_map`.
//!
//! Each part is a device with a number from 0 to 15. lv1 makes one region
//! of the partition for a device, and keeps the region's address in the
//! device's slot of the GPU object.
//!
//! Facts: `hcall:gpu_device_map`, `topic:lv1.gpu.device_table`.

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE};

/// The handler of hypercall 212 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuDeviceMapHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_device_map` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_DEVICE_MAP_HANDLERS: &[GpuDeviceMapHandler] = &[GpuDeviceMapHandler {
    firmware: "4.93",
    handler: 0x20_DB58,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_device_map_handler(firmware: &str) -> Option<&'static GpuDeviceMapHandler> {
    GPU_DEVICE_MAP_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The greatest device number that lv1 has a slot for
/// [OFW-4.93 lv1 a:0x20B530-0x20B534].
pub const GPU_DEVICE_MAX: u64 = 15;

/// The r3 of `gpu_device_map` when the partition holds no GPU open or the
/// device is above [`GPU_DEVICE_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE`
/// (-17), zero-extended [OFW-4.93 lv1 a:0x20B538-0x20B54C]
/// [OFW-4.93 lv1 a:0x20DE54-0x20DE5C].
pub const GPU_DEVICE_MAP_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The device with the region that programs and GPU commands use for semaphores.
///
/// Facts: `vsh.gpu_commands.channel_acquire`, `vsh.gpu_commands.channel_release`.
pub const GPU_SEMAPHORE_DEVICE: u64 = 8;

/// The size of the region of `device`, for each device that lv1 maps in the
/// GameOS partition with its default settings table: 1 to 8.
///
/// Facts: `topic:lv1.gpu.device_table`, `topic:lv1.gpu.device_checks`.
pub const fn gpu_device_bytes(device: u64) -> Option<u64> {
    match device {
        1 | 3 | 5 | 6 | 8 => Some(0x1000),
        2 => Some(0x8000),
        4 => Some(0x20_0000),
        7 => Some(0x1_0000),
        _ => None,
    }
}

/// The ID in the microtest suite of the console capture of the 4.93
/// kernel's records of its `gpu_device_map` calls.
pub const GPU_DEVICE_CAPTURE: &str = "lv2_gpu_device_records";

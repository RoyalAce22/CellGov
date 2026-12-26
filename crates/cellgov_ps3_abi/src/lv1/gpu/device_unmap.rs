//! The call that removes the region of a GPU device from the partition.
//!
//! Facts: `hcall:gpu_device_unmap`.

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The handler of hypercall 213 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuDeviceUnmapHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_device_unmap` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_DEVICE_UNMAP_HANDLERS: &[GpuDeviceUnmapHandler] = &[GpuDeviceUnmapHandler {
    firmware: "4.93",
    handler: 0x20_D774,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_device_unmap_handler(firmware: &str) -> Option<&'static GpuDeviceUnmapHandler> {
    GPU_DEVICE_UNMAP_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `gpu_device_unmap` when the partition holds no GPU open or
/// the device is above [`GPU_DEVICE_MAX`](super::GPU_DEVICE_MAX):
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x20B448-0x20B46C] [OFW-4.93 lv1 a:0x20DA50-0x20DA58].
pub const GPU_DEVICE_UNMAP_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of `gpu_device_unmap` for a device that is not mapped:
/// `LV1_NO_ENTRY` (-6), zero-extended [OFW-4.93 lv1 a:0x20B470-0x20B47C]
/// [OFW-4.93 lv1 a:0x21F4DC-0x21F4F8].
pub const GPU_DEVICE_UNMAP_NOT_MAPPED_R3: u64 = zero_extended(LV1_NO_ENTRY);

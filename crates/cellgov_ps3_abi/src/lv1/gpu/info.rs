//! The call that gives four values that describe the GPU.
//!
//! The low word of r3 is the mode, which selects the values.
//!
//! Facts: `hcall:gpu_get_info`, `topic:lv1.gpu.chip_values`.

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NOT_IMPLEMENTED};

/// The handler of hypercall 230 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuGetInfoHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_get_info` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_GET_INFO_HANDLERS: &[GpuGetInfoHandler] = &[GpuGetInfoHandler {
    firmware: "4.93",
    handler: 0x20_E394,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_get_info_handler(firmware: &str) -> Option<&'static GpuGetInfoHandler> {
    GPU_GET_INFO_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// Mode 1: the rows 128, 192, 256 and 320 of the GPU chip
/// [OFW-4.93 lv1 a:0x20E70C-0x20E77C].
pub const GPU_INFO_ROWS_128_TO_320: u32 = 1;

/// Mode 2: the rows 0 and 64 of the GPU chip, and two values of 0
/// [OFW-4.93 lv1 a:0x20E7D0-0x20E800].
pub const GPU_INFO_ROWS_0_AND_64: u32 = 2;

/// Mode 3: the two clocks and the two unit masks of the GPU
/// [OFW-4.93 lv1 a:0x20E804-0x20E8D0].
pub const GPU_INFO_CLOCKS_AND_UNITS: u32 = 3;

/// The first doubleword of each row of the GPU chip that modes 1 and 2
/// return.
///
/// CellGov chose 0 for every row, and did not take it from a console. No
/// source says what the rows hold, and a real row can identify one console.
///
/// Facts: `lv1.gpu.chip_values.1`, `lv1.gpu.info.chip_row_readers`.
pub const GPU_CHIP_ROW: u64 = 0;

/// The memory clock of the GPU in MHz, which mode 3 returns in r4.
///
/// Source: `rsx_driver_info_units`.
pub const GPU_MEMORY_CLOCK_MHZ: u64 = 650;

/// The core clock of the GPU in MHz, which mode 3 returns in r5.
///
/// Source: `rsx_driver_info_units`.
pub const GPU_CORE_CLOCK_MHZ: u64 = 500;

/// Bits 0 to 7 of GPU register 0x1540, which mode 3 returns in r6.
///
/// The value is that of the reference console.
///
/// Source: `rsx_driver_info_units`.
pub const GPU_UNIT_MASK_BITS_0_TO_7: u64 = 0x6F;

/// Bits 8 to 16 of GPU register 0x1540, which mode 3 returns in r7.
///
/// The value is that of the reference console.
///
/// Source: `rsx_driver_info_units`.
pub const GPU_UNIT_MASK_BITS_8_TO_16: u64 = 0xFF;

/// The r3 of `gpu_get_info` when the partition holds no GPU open:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x20E5E4-0x20E5EC].
pub const GPU_GET_INFO_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of `gpu_get_info` for a mode that is not 1, 2 or 3:
/// `LV1_NOT_IMPLEMENTED` (-20), zero-extended
/// [OFW-4.93 lv1 a:0x20E6E4-0x20E704].
pub const GPU_GET_INFO_MODE_R3: u64 = zero_extended(LV1_NOT_IMPLEMENTED);

/// The microtest ID of the console capture that holds the clocks and the
/// unit masks of a context's driver info block.
pub const GPU_CHIP_VALUES_CAPTURE: &str = "rsx_driver_info_units";

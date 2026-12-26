//! The real addresses of the regions that lv1 maps in the partition for
//! the GPU.
//!
//! Most of the regions lie in one of two windows of the GPU: its registers
//! or its local memory. lv1 keeps some areas at fixed distances below the
//! end of the local memory. One region of the GPU open is lv1's own memory,
//! whose real address no call gives the partition.
//!
//! Facts: `topic:lv1.gpu.real_addresses`, `topic:lv1.gpu.open_regions`,
//! `topic:lv1.gpu.device_table`.

use super::memory::{GPU_LOCAL_MEMORY_BYTES, GPU_LOCAL_MEMORY_KEPT_BYTES};

/// The real address of the GPU's registers.
///
/// Facts: `topic:lv1.gpu.real_addresses`.
pub const GPU_REGISTERS_REAL: u64 = 0x280_0000_0000;

/// The size of the window of the GPU's registers.
///
/// Facts: `topic:lv1.gpu.real_addresses`.
pub const GPU_REGISTERS_BYTES: u64 = 0x200_0000;

/// The real address of the audio register base. The register at the offset
/// 0x100 is the first register of the region of device 2.
///
/// Facts: `lv1.gpu.device_table.device_2`,
/// `hw.audio_output.registers_at_start.base`.
pub const AUDIO_REGISTER_BASE: u64 = GPU_REGISTERS_REAL + 0x8_0000;

/// The real address of the GPU's local memory.
///
/// Facts: `topic:lv1.gpu.real_addresses`.
pub const GPU_LOCAL_MEMORY_REAL: u64 = 0x280_8000_0000;

/// The real address of the kept area of the GPU open: the start of the
/// part of the local memory that lv1 keeps.
///
/// Facts: `topic:lv1.gpu.real_addresses`.
pub const GPU_KEPT_AREA_REAL: u64 =
    GPU_LOCAL_MEMORY_REAL + GPU_LOCAL_MEMORY_BYTES - GPU_LOCAL_MEMORY_KEPT_BYTES;

/// The real address of the register area of the GPU open
/// [OFW-4.93 lv1 a:0x21CC00-0x21CC34].
pub const GPU_REGISTER_AREA_REAL: u64 = GPU_REGISTERS_REAL + 0xC0_0000;

/// The distance of the region of device 1 below the end of the local
/// memory [OFW-4.93 lv1 a:0x35BB60-0x35BB7F].
const DEVICE_1_BELOW_END: u64 = 0xE_0000;

/// The distance of the region of device 8 below the end of the local
/// memory [OFW-4.93 lv1 a:0x35BB80-0x35BB9F].
const DEVICE_8_BELOW_END: u64 = 0xF_0000;

/// The real address that lv1 keeps for the region of `device`, or `None` for
/// a device to which [`gpu_device_bytes`](super::gpu_device_bytes) gives no
/// size.
///
/// The address of device 2 is not a multiple of a page.
///
/// Facts: `topic:lv1.gpu.device_table`.
pub const fn gpu_device_real(device: u64) -> Option<u64> {
    let local_memory_end = GPU_LOCAL_MEMORY_REAL + GPU_LOCAL_MEMORY_BYTES;
    match device {
        1 => Some(local_memory_end - DEVICE_1_BELOW_END),
        2 => Some(GPU_REGISTERS_REAL + 0x8_0100),
        3 => Some(GPU_REGISTERS_REAL + 0x100_0000),
        4 => Some(GPU_REGISTERS_REAL + 0x180_0000),
        5 => Some(GPU_REGISTERS_REAL + 0x8_A000),
        6 => Some(GPU_REGISTERS_REAL + 0x20_0000),
        7 => Some(GPU_REGISTERS_REAL + 0x60_0000),
        8 => Some(local_memory_end - DEVICE_8_BELOW_END),
        _ => None,
    }
}

/// The base-2 logarithm of the page size of the local memory region of the
/// GPU open [OFW-4.93 lv1 a:0x211B6C-0x211B98].
pub const GPU_LOCAL_MEMORY_PAGE_SHIFT: u32 = 20;

/// The base-2 logarithm of the page size of each other region of the GPU.
///
/// Facts: `lv1.gpu.open_regions.3`, `lv1.gpu.open_regions.5`,
/// `lv1.gpu.device_table.3`.
pub const GPU_REGION_PAGE_SHIFT: u32 = 12;

/// The r3 of `write_htab_entry` for a page larger than the page size of the
/// GPU region that holds it. It equals the r3 of the same check on an MMIO
/// mapping.
///
/// Facts: `topic:lv1.gpu.region_translation`.
pub const WRITE_HTAB_GPU_PAGE_SIZE_R3: u64 = crate::lv1::device_bus::WRITE_HTAB_MMIO_PAGE_SIZE_R3;

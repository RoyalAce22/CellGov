//! The driver info block that lv1 fills for a new GPU context.
//!
//! Facts: `topic:lv1.gpu.driver_info_block`.

use cellgov_ps3_abi::lv1::gpu::*;
use cellgov_ps3_abi::lv2::rsx::driver_info as offset;
use cellgov_ps3_abi::lv2::rsx::driver_info_init as init;

use super::{GpuContext, GpuMemoryAllocation};

/// The offset of the low word of the system mode.
const SYSTEM_MODE: usize = offset::SYSTEM_MODE_OFFSET + 4;

/// What the driver info block of a new context depends on.
pub(super) struct DriverInfo {
    /// The slot of the context.
    pub(super) slot: u32,
    /// The context.
    pub(super) context: GpuContext,
    /// The memory allocation of the context.
    pub(super) allocation: GpuMemoryAllocation,
    /// The id of the context's irq outlet.
    pub(super) outlet: u64,
}

/// The words of a driver info block.
struct Block(Vec<u8>);

impl Block {
    fn put<const N: usize>(&mut self, at: usize, bytes: [u8; N]) {
        self.0[at..at + N].copy_from_slice(&bytes);
    }

    fn word(&mut self, at: usize, word: u32) {
        self.put(at, word.to_be_bytes());
    }
}

impl DriverInfo {
    /// The system mode that the context keeps
    /// [OFW-4.93 lv1 a:0x214F24-0x214F3C].
    fn kept_mode(&self) -> u64 {
        let mode = self.context.system_mode;
        if mode & GPU_CONTEXT_MODE_CLEARS != 0 {
            mode & !GPU_CONTEXT_MODE_CLEARED
        } else {
            mode
        }
    }

    /// The bytes that lv1 clears and then fills.
    ///
    /// lv1 stores the low word of each wider value.
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut block = Block(vec![0; GPU_DRIVER_INFO_CLEARED_BYTES as usize]);
        let mode = self.kept_mode();
        let [memory, r4, r5, tiles, zculls] = self.allocation.shares;
        let window = gpu_context_io_window(self.slot, self.context.system_mode);
        let memory_start = u64::from(memory.first) * GPU_MEMORY_RESOURCES[0].unit;
        let cause_mask = if mode & GPU_CONTEXT_CAUSES_MASKED != 0 {
            0
        } else {
            u32::MAX
        };
        let words = [
            (offset::VERSION_DRIVER_OFFSET, init::VERSION_DRIVER),
            (offset::VERSION_GPU_OFFSET, init::VERSION_GPU),
            (offset::MEMORY_SIZE_OFFSET, memory.amount as u32),
            (offset::HARDWARE_CHANNEL_OFFSET, self.slot),
            (offset::NVCORE_FREQUENCY_OFFSET, init::NVCORE_FREQUENCY),
            (offset::MEMORY_FREQUENCY_OFFSET, init::MEMORY_FREQUENCY),
            (GPU_DRIVER_INFO_TILE_UNITS, tiles.units),
            (GPU_DRIVER_INFO_ZCULL_UNITS, zculls.units),
            (GPU_DRIVER_INFO_R4_AMOUNT, r4.amount as u32),
            (GPU_DRIVER_INFO_R5_AMOUNT, r5.amount as u32),
            (
                offset::REPORTS_NOTIFY_OFFSET_FIELD,
                GPU_REPORTS_NOTIFY_OFFSET as u32,
            ),
            (offset::REPORTS_OFFSET_FIELD, 0),
            (
                offset::REPORTS_REPORT_OFFSET_FIELD,
                GPU_REPORTS_REPORT_OFFSET as u32,
            ),
            (SYSTEM_MODE, mode as u32),
            (GPU_DRIVER_INFO_OUTLET, self.outlet as u32),
            (GPU_DRIVER_INFO_CAUSE_MASK, cause_mask),
            (GPU_DRIVER_INFO_MEMORY_START, memory_start as u32),
            (GPU_DRIVER_INFO_IO_WINDOW, window.address as u32),
        ];
        let handles = GPU_DRIVER_INFO_DMA_HANDLES
            .into_iter()
            .chain(GPU_DRIVER_INFO_ENGINE_HANDLES);
        for (at, word) in words.into_iter().chain(handles) {
            block.word(at, word);
        }
        if mode & GPU_CONTEXT_VIDEO_DMA != 0 {
            block.word(GPU_DRIVER_INFO_VIDEO_DMA, GPU_VIDEO_DMA_HANDLE);
        }
        for (index, handle) in (0..).zip(GPU_NOTIFIER_HANDLE..GPU_NOTIFIER_HANDLE + GPU_NOTIFIERS) {
            block.word(GPU_DRIVER_INFO_NOTIFIERS + index * 4, handle);
        }
        let high_mask = GPU_UNIT_MASK_BITS_8_TO_16 as u16;
        let low_mask = GPU_UNIT_MASK_BITS_0_TO_7 as u8;
        block.put(
            GPU_DRIVER_INFO_UNIT_COUNTS,
            [
                high_mask.count_ones() as u8,
                (low_mask.count_ones() * 4) as u8,
                GPU_MEMORY_PARTITIONS,
            ],
        );
        block.put(GPU_DRIVER_INFO_UNIT_MASKS, high_mask.to_be_bytes());
        block.put(GPU_DRIVER_INFO_UNIT_MASKS + 2, [low_mask]);
        block.0
    }
}

#[cfg(test)]
#[path = "tests/driver_info_console_tests.rs"]
mod console_tests;

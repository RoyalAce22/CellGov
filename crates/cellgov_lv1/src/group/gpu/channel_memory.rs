//! Where the GPU finds the memory that the commands of a context name.

use cellgov_ps3_abi::lv1::device_bus::{io_segment_index, IOPTE_PP_READ, IO_SEGMENT_SHIFT};
use cellgov_ps3_abi::lv1::gpu::{gpu_context_io_window, gpu_device_real, GpuSemaphoreArea};

use super::storage::reports_real;
use super::GpuState;
use crate::group::device_bus::IoPage;
use crate::group::memory::region::MemoryState;

/// Why the GPU gets no byte at an offset of a context's I/O window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GpuIoError {
    /// The partition holds no context in the slot.
    #[error("the partition holds no such context")]
    NoContext,
    /// The offset lies outside the I/O window of the context.
    #[error("the offset lies outside the I/O window of the context")]
    OutsideWindow,
    /// No I/O page table entry maps the page.
    #[error("no I/O page table entry maps the page")]
    NoPage,
    /// The I/O page table entry of the page gives no read right.
    #[error("the I/O page table entry of the page gives no read right")]
    NoReadRight,
    /// CellGov holds no storage for the memory that the entry maps.
    #[error("CellGov holds no storage for the memory that the page maps")]
    NoStorage,
}

impl GpuState {
    /// The real address in CellGov's storage of the byte at `offset` in the
    /// I/O window of the context in slot `slot`, for a read of the GPU.
    ///
    /// # Errors
    ///
    /// Returns a [`GpuIoError`] when the GPU can read no byte there.
    pub fn io_read_real(
        &self,
        slot: u32,
        offset: u32,
        memory: &MemoryState,
    ) -> Result<u64, GpuIoError> {
        let context = self.contexts().get(&slot).ok_or(GpuIoError::NoContext)?;
        let window = gpu_context_io_window(slot, context.system_mode);
        let offset = u64::from(offset);
        if offset >= window.size {
            return Err(GpuIoError::OutsideWindow);
        }
        let address = window.address + offset;
        let segment = io_segment_index(address);
        let shift = self
            .io_segments()
            .get(&segment)
            .ok_or(GpuIoError::NoPage)?
            .page_shift;
        let page = IoPage {
            segment,
            page: (address & ((1 << IO_SEGMENT_SHIFT) - 1)) >> shift,
        };
        let entry = self.io_page_table().get(&page).ok_or(GpuIoError::NoPage)?;
        if entry.flags & IOPTE_PP_READ == 0 {
            return Err(GpuIoError::NoReadRight);
        }
        let lpar_address = entry.lpar_address + (address & ((1 << shift) - 1));
        memory
            .regions()
            .iter()
            .find_map(|region| {
                let at = lpar_address.checked_sub(region.lpar_address)?;
                (at < region.size).then_some(memory.storage_of(region)? + at)
            })
            .ok_or(GpuIoError::NoStorage)
    }
}

// A caller drops the release of a semaphore that has no real address, so
// device 8 must have one.
const _: () = assert!(gpu_device_real(8).is_some());

/// The real address of the first semaphore of `area` for the context in
/// slot `slot`.
pub fn gpu_semaphores_real(slot: u32, area: GpuSemaphoreArea) -> Option<u64> {
    match area {
        GpuSemaphoreArea::Labels => Some(reports_real(slot)),
        GpuSemaphoreArea::Device8 => gpu_device_real(8),
    }
}

#[cfg(test)]
#[path = "tests/channel_memory_tests.rs"]
mod tests;

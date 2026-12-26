//! The set-up of the frame buffer copy, an operation of
//! `gpu_context_attribute`.
//!
//! A set-up that passes lv1's checks starts the GPU on a command list that
//! lv1 writes in guest memory. The model runs no such list and does not make
//! lv1's checks of the buffer's pages. So each set-up that passes the size
//! checks is a refusal, and the partition never has a set-up.
//!
//! Facts: `topic:lv1.gpu.frame_buffer_copy`.

use cellgov_ps3_abi::lv1::gpu::*;
use cellgov_ps3_abi::lv1::interrupt::region_lookup_base;

use super::attribute::OperationError;
use crate::answer::UnmodelledError;
use crate::group::memory::region::{real_mode_size, MemoryState};
use crate::request::HypercallRequest;

/// The set-up in a memory region whose size the model does not know.
const REGION_NOT_HELD: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute operation 0x600 with a command buffer in neither a real mode \
     region of a known size nor a region that allocate_memory created",
);

/// The set-up that passes the size checks.
const GPU_RUNS_LIST: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute operation 0x600 whose command buffer passes the size checks: lv1 \
     checks the pages of the buffer and then starts the GPU on a command list in it",
);

/// Why the set-up of `request` fails. The model answers no set-up with
/// success.
///
/// lv1 also refuses a memory region whose class is not that of an
/// `allocate_memory` region, or that has bit 0 of its flags set. The regions
/// that the model holds pass both checks:
/// - `allocate_memory` gives a region that class, and the model holds no
///   region with a flag;
/// - for the real mode region, `configure_irq_state_bitmap` makes the same
///   two checks, and the call of the console's kernel passes them.
///
/// Facts: `lv1.gpu.frame_buffer_copy.setup_class`,
/// `lv1.gpu.frame_buffer_copy.setup_order`,
/// `lv1.interrupt.configure_irq_state_bitmap.region_class`,
/// `lv1.interrupt.configure_irq_state_bitmap.region_flag_source`.
pub(super) fn set_up(
    request: &HypercallRequest,
    firmware: &str,
    memory: &MemoryState,
) -> OperationError {
    if request.r(6) < GPU_COPY_SETUP_BYTES {
        return OperationError::Failed(GPU_COPY_SETUP_SIZE_R3);
    }
    let address = request.r(5);
    let base = region_lookup_base(address);
    let size = if base == 0 {
        real_mode_size(firmware)
    } else {
        let mut regions = memory.regions().iter();
        let region = regions.find(|region| region.lpar_address == base);
        region.map(|region| region.size)
    };
    let Some(size) = size else {
        return REGION_NOT_HELD.into();
    };
    match size.checked_sub(address - base) {
        None | Some(0) => OperationError::Failed(GPU_COPY_SETUP_NO_REGION_R3),
        Some(left) if left < GPU_COPY_SETUP_BYTES => {
            OperationError::Failed(GPU_COPY_SETUP_REGION_R3)
        }
        Some(_) => GPU_RUNS_LIST.into(),
    }
}

#[cfg(test)]
#[path = "tests/frame_buffer_copy_tests.rs"]
mod tests;

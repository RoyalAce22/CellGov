//! Hypercall 230, `gpu_get_info`: lv1 gives four values that describe the
//! GPU of the console.
//!
//! The handler answers the clocks and the unit masks at 4.93. The two
//! modes that read rows of the GPU chip are refusals that name them.

use cellgov_ps3_abi::lv1::call::GPU_GET_INFO;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_get_info_handler, GPU_CORE_CLOCK_MHZ, GPU_GET_INFO_MODE_R3, GPU_GET_INFO_R3,
    GPU_INFO_CLOCKS_AND_UNITS, GPU_INFO_ROWS_0_AND_64, GPU_INFO_ROWS_128_TO_320,
    GPU_MEMORY_CLOCK_MHZ, GPU_UNIT_MASK_BITS_0_TO_7, GPU_UNIT_MASK_BITS_8_TO_16,
};

use super::GpuState;
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_GET_INFO,
    name: "gpu_get_info",
    cost: None,
    handler: |request, input| get_info(request, input.firmware, input.groups.gpu()),
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_get_info at a firmware whose lv1 handler is not read");

/// The call with mode 1.
const ROWS_128_TO_320: UnmodelledError = UnmodelledError::new(
    "a gpu_get_info of mode 1, which reads the rows 128, 192, 256 and 320 of the GPU chip: no \
     source gives their values",
);

/// The call with mode 2.
const ROWS_0_AND_64: UnmodelledError = UnmodelledError::new(
    "a gpu_get_info of mode 2, which reads the rows 0 and 64 of the GPU chip: no source gives \
     their values",
);

/// Gives four values that describe the GPU (hypercall 230).
///
/// The low word of r3 is the mode. For [`GPU_INFO_CLOCKS_AND_UNITS`], r3 is
/// 0, and the outputs are:
/// - r4: [`GPU_MEMORY_CLOCK_MHZ`];
/// - r5: [`GPU_CORE_CLOCK_MHZ`];
/// - r6: [`GPU_UNIT_MASK_BITS_0_TO_7`];
/// - r7: [`GPU_UNIT_MASK_BITS_8_TO_16`].
///
/// With no GPU open, r3 is [`GPU_GET_INFO_R3`]. With an open and a mode that
/// is not 1, 2 or 3, r3 is [`GPU_GET_INFO_MODE_R3`]. A failure clears r4 to
/// r7, and each answer clears r8 to r10.
///
/// lv1 also fails the call for a partition whose object holds a nonzero
/// byte at +153. The byte is 0 for the GameOS partition, so the model does
/// not make that check.
///
/// The model makes these assumptions:
/// - lv1's GPU state word holds 0. A nonzero word needs a `gpu_open` that
///   CellGov refuses.
/// - The clocks and the unit masks hold the values of the reference
///   console's driver info block. lv1 fills that block when it allocates a
///   context, and the handler reads the GPU registers again at each call.
///
/// # Errors
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the partition holds a GPU open, and the mode is
///   [`GPU_INFO_ROWS_128_TO_320`] or [`GPU_INFO_ROWS_0_AND_64`].
///
/// Facts: `hcall:gpu_get_info`, `topic:lv1.gpu.device_checks`.
pub(crate) fn get_info(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
) -> HypercallDisposition {
    if firmware.and_then(gpu_get_info_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let failed = |r3| HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []));
    if state.gpu_open().is_none() {
        return failed(GPU_GET_INFO_R3);
    }
    match request.r(3) as u32 {
        GPU_INFO_ROWS_128_TO_320 => ROWS_128_TO_320.refusal(request),
        GPU_INFO_ROWS_0_AND_64 => ROWS_0_AND_64.refusal(request),
        GPU_INFO_CLOCKS_AND_UNITS => HypercallDisposition::Answered(HypercallAnswer::success([
            GPU_MEMORY_CLOCK_MHZ,
            GPU_CORE_CLOCK_MHZ,
            GPU_UNIT_MASK_BITS_0_TO_7,
            GPU_UNIT_MASK_BITS_8_TO_16,
        ])),
        _ => failed(GPU_GET_INFO_MODE_R3),
    }
}

#[cfg(test)]
#[path = "tests/info_tests.rs"]
mod tests;

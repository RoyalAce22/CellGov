//! Hypercall 212, `gpu_device_map`: lv1 maps a device of the GPU in the
//! calling partition.
//!
//! The handler answers the call at 4.93; see
//! [`cellgov_ps3_abi::lv1::gpu::gpu_device_bytes`].

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::GPU_DEVICE_MAP;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_device_bytes, gpu_device_map_handler, GPU_DEVICE_MAP_R3, GPU_DEVICE_MAX,
    GPU_SEMAPHORE_DEVICE,
};

use super::GpuChange;
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::memory::allocator::{CounterDraw, HeldRegions};
use crate::group::memory::MemoryChange;
use crate::group::state::GroupStates;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_DEVICE_MAP,
    name: "gpu_device_map",
    cost: None,
    handler: |request, input| map_device(request, input.firmware, input.groups),
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_device_map at a firmware whose lv1 handler is not read");

/// The call for a device that the partition holds mapped.
const ALREADY_MAPPED: UnmodelledError = UnmodelledError::new(
    "a gpu_device_map of a device that is already mapped, whose r4 and r5 lv1 leaves as stack \
     values",
);

/// The call for device 0.
const DEVICE_0: UnmodelledError = UnmodelledError::new(
    "a gpu_device_map of device 0, which lv1 refuses and whose r5 lv1 leaves as a stack value",
);

/// The call for a device from 9 to 15.
const PRIVILEGED_DEVICE: UnmodelledError = UnmodelledError::new(
    "a gpu_device_map of a device from 9 to 15, which lv1 refuses and whose r4 and r5 lv1 leaves \
     as stack values",
);

/// The call at a firmware whose region counter no source gives.
const NO_COUNTER: UnmodelledError =
    UnmodelledError::new("a gpu_device_map at a firmware with an unknown region counter");

/// The region of a device that `gpu_device_map` mapped.
///
/// [`gpu_device_bytes`] gives the size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuDeviceRegion {
    /// The logical partition address, which the answer put in r4.
    pub lpar_address: u64,
}

/// Field 1: the logical partition address.
impl LaneValue for GpuDeviceRegion {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.lpar_address);
    }
}

/// Maps a device of the GPU in the calling partition (hypercall 212).
///
/// On success, r3 is 0, r4 is the logical partition address of the
/// device's region and r5 is its size. The region takes a value of the
/// partition's region counter. With no GPU open, or a device above
/// [`GPU_DEVICE_MAX`], r3 is [`GPU_DEVICE_MAP_R3`] and r4 and r5 are 0. The
/// answer clears r6 to r10.
///
/// lv1 maps device 4 only while the byte at +153 of the partition's object
/// is 0. The byte stays 0 for the GameOS partition, whose profile is
/// `PS3_LPAR`.
///
/// The model makes these assumptions:
/// - lv1's GPU state word holds 0. A nonzero word needs a `gpu_open` that
///   CellGov refuses.
/// - lv1's settings table holds the values of lv1's default text. lv1
///   maps no device 0 and none of the devices 9 to 15 with them.
/// - lv1's allocations of its objects succeed.
///
/// # Errors
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the state holds the device mapped;
/// - the device is 0 or from 9 to 15;
/// - no source gives the region counter for `firmware`, or
///   [`CounterDraw::place`] gives the region no address.
///
/// Facts: `hcall:gpu_device_map`, `topic:lv1.gpu.device_checks`.
pub(crate) fn map_device(
    request: &HypercallRequest,
    firmware: Option<&str>,
    groups: &GroupStates,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| gpu_device_map_handler(fw).is_some()) else {
        return UNREAD_FIRMWARE.refusal(request);
    };
    let (state, device) = (groups.gpu(), request.r(3));
    if state.gpu_open().is_none() || device > GPU_DEVICE_MAX {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(GPU_DEVICE_MAP_R3, []));
    }
    if state.device_regions().contains_key(&device) {
        return ALREADY_MAPPED.refusal(request);
    }
    let Some(size) = gpu_device_bytes(device) else {
        let refused = match device {
            0 => DEVICE_0,
            _ => PRIVILEGED_DEVICE,
        };
        return refused.refusal(request);
    };
    let Some(mut draw) = CounterDraw::of(groups.memory().regions(), firmware) else {
        return NO_COUNTER.refusal(request);
    };
    let placed = match draw.place(size, &HeldRegions::of(groups)) {
        Ok(placed) => placed,
        Err(missing) => return UnmodelledError::new(missing.what()).refusal(request),
    };
    let region = GpuDeviceRegion {
        lpar_address: placed.address,
    };
    let mut answer = HypercallAnswer::success([region.lpar_address, size]);
    if device == GPU_SEMAPHORE_DEVICE {
        // CellGov chose the first bytes of the region; see `super::storage`.
        answer = answer.assuming(unmodelled("the first bytes of the GPU's semaphore region"));
    }
    answer.push_change(GpuChange::DeviceMapped { device, region });
    answer.push_change(MemoryChange::CounterTaken(placed.counter));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/device_map_tests.rs"]
pub(super) mod tests;

#[cfg(test)]
#[path = "tests/device_map_console_tests.rs"]
pub(super) mod console_tests;

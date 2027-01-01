//! Hypercall 214, `gpu_memory_allocate`: lv1 gives the calling partition
//! a part of the GPU's local memory and of four other GPU resources.
//!
//! The handler answers the call at 4.93; see
//! [`cellgov_ps3_abi::lv1::gpu::GPU_MEMORY_RESOURCES`].

use std::collections::BTreeMap;

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::GPU_MEMORY_ALLOCATE;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_memory_allocate_handler, gpu_memory_handle, GPU_ALLOCATABLE_BYTES, GPU_MEMORY_ALLOCATE_R3,
    GPU_MEMORY_RESOURCES, GPU_MEMORY_SLOTS,
};

use super::{GpuChange, GpuState};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_MEMORY_ALLOCATE,
    name: "gpu_memory_allocate",
    cost: None,
    handler: |request, input| allocate(request, input.firmware, input.groups.gpu()),
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_memory_allocate at a firmware whose lv1 handler is not read");

/// The part of one resource that an allocation holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuMemoryShare {
    /// The amount that the call asked for, in the unit of its argument.
    pub amount: u64,
    /// The first unit of the share.
    pub first: u32,
    /// The count of units in the share. It is 0 for an amount below one
    /// unit.
    pub units: u32,
}

/// One allocation of `gpu_memory_allocate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuMemoryAllocation {
    /// The logical partition address of the local memory, which the
    /// answer put in r5.
    pub lpar_address: u64,
    /// The shares of [`GPU_MEMORY_RESOURCES`], in that order.
    pub shares: [GpuMemoryShare; GPU_MEMORY_RESOURCES.len()],
}

/// Field 1 is the address. Field 2 holds the amount of each share by its
/// index, and field 3 the first unit of each share. The amount gives the
/// count of units.
impl LaneValue for GpuMemoryAllocation {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.lpar_address);
        for (index, share) in (0..).zip(&self.shares) {
            lanes.lane(2, index, share.amount);
            lanes.lane(3, index, u64::from(share.first));
        }
    }
}

/// The first run of `wanted` free units below `units`, or `None` when no
/// free run is long enough.
///
/// A request for no unit gets the unit 0 [OFW-4.93 lv1 a:0x21757C].
fn first_free_run(
    units: u32,
    wanted: u32,
    taken: impl Iterator<Item = GpuMemoryShare>,
) -> Option<u32> {
    if wanted == 0 {
        return Some(0);
    }
    let mut used: Vec<_> = taken.filter(|share| share.units > 0).collect();
    used.sort_unstable_by_key(|share| share.first);
    let mut first = 0;
    for share in used {
        if share.first - first >= wanted {
            return Some(first);
        }
        first = share.first + share.units;
    }
    (units - first >= wanted).then_some(first)
}

/// The slot, and the shares of the resources, that lv1 gives a call for
/// `amounts`, or `None` when lv1 fails the call.
fn place(
    amounts: [u64; GPU_MEMORY_RESOURCES.len()],
    held: &BTreeMap<u32, GpuMemoryAllocation>,
) -> Option<(u32, [GpuMemoryShare; GPU_MEMORY_RESOURCES.len()])> {
    let slot = (0..GPU_MEMORY_SLOTS).find(|slot| !held.contains_key(slot))?;
    if !amounts[0].is_multiple_of(GPU_MEMORY_RESOURCES[0].unit) {
        return None;
    }
    let mut shares = [GpuMemoryShare::default(); GPU_MEMORY_RESOURCES.len()];
    for (index, resource) in GPU_MEMORY_RESOURCES.iter().enumerate() {
        let amount = amounts[index];
        let units = resource.units_for(amount);
        let taken = held.values().map(|allocation| allocation.shares[index]);
        let first = first_free_run(resource.units, units, taken)?;
        shares[index] = GpuMemoryShare {
            amount,
            first,
            units,
        };
    }
    Some((slot, shares))
}

/// Allocates GPU local memory for the calling partition (hypercall 214).
///
/// On success, r3 is 0, r4 holds the memory handle and r5 the logical
/// partition address of the memory. The answer carries the allocation.
/// Each failure gets [`GPU_MEMORY_ALLOCATE_R3`], and lv1 keeps no share of
/// a failed call. The answer clears the other registers through r10.
///
/// The model makes these assumptions:
/// - lv1's GPU state word holds 0 or 1.
/// - The allocation of lv1's memory object gives an object.
///
/// # Errors
///
/// The call is a refusal when no lv1 image read shows the handler for
/// `firmware`.
pub(crate) fn allocate(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
) -> HypercallDisposition {
    if firmware.and_then(gpu_memory_allocate_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let size = match request.r(3) {
        0 => GPU_ALLOCATABLE_BYTES,
        size => size,
    };
    let amounts = [size, request.r(4), request.r(5), request.r(6), request.r(7)];
    let placed = state
        .regions()
        .zip(place(amounts, state.memory_allocations()));
    let Some((regions, (slot, shares))) = placed else {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            GPU_MEMORY_ALLOCATE_R3,
            [],
        ));
    };
    let offset = u64::from(shares[0].first) * GPU_MEMORY_RESOURCES[0].unit;
    let lpar_address = regions.local_memory + offset;
    let mut answer = HypercallAnswer::success([gpu_memory_handle(slot), lpar_address])
        .assuming(unmodelled("the first bytes of the GPU's local memory"));
    answer.push_change(GpuChange::MemoryAllocated {
        slot,
        allocation: GpuMemoryAllocation {
            lpar_address,
            shares,
        },
    });
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/memory_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/memory_console_tests.rs"]
mod console_tests;

//! Hypercall 213, `gpu_device_unmap`: lv1 removes the region of a GPU
//! device from the calling partition.
//!
//! The handler answers the call at 4.93.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::GPU_DEVICE_UNMAP;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_device_unmap_handler, GPU_DEVICE_MAX, GPU_DEVICE_UNMAP_NOT_MAPPED_R3, GPU_DEVICE_UNMAP_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::region_page::device_pages;
use super::{GpuChange, GpuState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::memory::address_space::AddressSpaceState;
use crate::group::memory::region_unmap::unmap_reals;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_DEVICE_UNMAP,
    name: "gpu_device_unmap",
    cost: None,
    handler: |request, input| {
        let spaces = input.groups.memory().spaces();
        let unmapped = unmap_device(request, input.firmware, input.groups.gpu());
        with_entries_unmapped(unmapped, request, spaces, input.storage)
    },
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_device_unmap at a firmware whose lv1 handler is not read");

/// Removes the region of a GPU device from the calling partition
/// (hypercall 213).
///
/// On success, r3 is 0 and the partition no longer holds the region. The
/// region counter keeps its value. With no GPU open, or a device above
/// [`GPU_DEVICE_MAX`], r3 is [`GPU_DEVICE_UNMAP_R3`]. For a device that is
/// not mapped, r3 is [`GPU_DEVICE_UNMAP_NOT_MAPPED_R3`]. The answer clears
/// r4 to r10.
///
/// The model makes these assumptions:
/// - lv1's GPU state word holds 0. A nonzero word needs a `gpu_open` that
///   CellGov refuses.
/// - lv1 reclaims the region object before a later region takes its
///   address.
///
/// The registered handler adds the page table writes of
/// [`with_entries_unmapped`].
///
/// # Errors
///
/// The call is a refusal when no lv1 image read shows the handler for
/// `firmware`.
///
/// Facts: `hcall:gpu_device_unmap`.
pub(crate) fn unmap_device(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
) -> HypercallDisposition {
    if firmware.and_then(gpu_device_unmap_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let failed = |r3| HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []));
    let device = request.r(3);
    if state.gpu_open().is_none() || device > GPU_DEVICE_MAX {
        return failed(GPU_DEVICE_UNMAP_R3);
    }
    if !state.device_regions().contains_key(&device) {
        return failed(GPU_DEVICE_UNMAP_NOT_MAPPED_R3);
    }
    let mut answer = HypercallAnswer::success([]);
    answer.push_change(GpuChange::DeviceUnmapped { device });
    HypercallDisposition::Answered(answer)
}

/// `disposition` with the writes that clear V in each valid page table
/// entry that maps a page of the unmapped region; see [`unmap_reals`].
///
/// lv1's free function tears the region down with the function of a logical
/// SPE's regions [OFW-4.93 lv1 a:0x2DCBB4-0x2DCBC4].
///
/// A page table with a byte that a device owns makes the call a refusal.
fn with_entries_unmapped(
    mut disposition: HypercallDisposition,
    request: &HypercallRequest,
    spaces: &AddressSpaceState,
    storage: &GuestMemory,
) -> HypercallDisposition {
    let HypercallDisposition::Answered(answer) = &mut disposition else {
        return disposition;
    };
    if answer.r3 != zero_extended(LV1_SUCCESS) {
        return disposition;
    }
    let pages: Vec<_> = device_pages(request.r(3)).into_iter().collect();
    match unmap_reals(request, storage, spaces, &pages) {
        Ok(writes) => {
            answer.effects.extend(writes);
            disposition
        }
        Err(unread) => unread.refusal(
            request,
            "a gpu_device_unmap call's page table search",
            "a gpu_device_unmap call with no storage for a page table",
        ),
    }
}

#[cfg(test)]
#[path = "tests/device_unmap_tests.rs"]
mod tests;

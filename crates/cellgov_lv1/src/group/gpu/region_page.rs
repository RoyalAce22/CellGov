//! The answer of `write_htab_entry` for a page in a region of the GPU: a
//! region of the GPU open, or the region of a mapped device.
//!
//! lv1 translates a page to the real address of the region plus the page's
//! offset. Its translation checks the page's size; see
//! [`WRITE_HTAB_GPU_PAGE_SIZE_R3`].
//!
//! Facts: `topic:lv1.gpu.region_translation`.

use std::ops::Range;

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::ppu_mmu::SMALL_PAGE_LOG2;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_device_bytes, gpu_device_real, GPU_CONTEXT_SLOTS, GPU_KEPT_AREA_REAL,
    GPU_LOCAL_MEMORY_PAGE_SHIFT, GPU_LOCAL_MEMORY_REAL, GPU_OPEN_REGION_SIZES,
    GPU_REGION_PAGE_SHIFT, GPU_REGISTER_AREA_REAL, GPU_REPORTS_BYTES, WRITE_HTAB_GPU_PAGE_SIZE_R3,
};

use super::storage::{holds_gpu_memory, GPU_LV1_AREA_BASE};
use super::GpuState;

/// The answer of `write_htab_entry` for a valid entry whose page lies in a
/// region of the GPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GpuRegionPage {
    /// The page lies at this real address.
    Real(u64),
    /// lv1's translation refuses the entry with this r3.
    Lv1(u64),
    /// CellGov refuses the entry for this reason.
    Refused(&'static str),
}

/// One region of the GPU.
struct GpuRegion {
    lpar_address: u64,
    size: u64,
    page_shift: u32,
    real: u64,
}

/// Each region of the GPU that the partition holds.
fn regions(gpu: &GpuState) -> impl Iterator<Item = GpuRegion> + '_ {
    let reals = [
        (GPU_LOCAL_MEMORY_REAL, GPU_LOCAL_MEMORY_PAGE_SHIFT),
        (GPU_LV1_AREA_BASE, GPU_REGION_PAGE_SHIFT),
        (GPU_KEPT_AREA_REAL, GPU_REGION_PAGE_SHIFT),
        (GPU_REGISTER_AREA_REAL, GPU_REGION_PAGE_SHIFT),
    ];
    let open = gpu.regions().into_iter().flat_map(move |open| {
        let sized = open.addresses().into_iter().zip(GPU_OPEN_REGION_SIZES);
        sized
            .zip(reals)
            .map(|((lpar_address, size), (real, page_shift))| GpuRegion {
                lpar_address,
                size,
                page_shift,
                real,
            })
    });
    let devices = gpu.device_regions().iter();
    let devices = devices.filter_map(|(&device, region)| {
        Some(GpuRegion {
            lpar_address: region.lpar_address,
            size: gpu_device_bytes(device)?,
            page_shift: GPU_REGION_PAGE_SHIFT,
            real: gpu_device_real(device)?,
        })
    });
    open.chain(devices)
}

/// The answer for a valid entry whose page of 2^`shift` bytes lies at the
/// logical partition address `address`.
///
/// The answer is `None` when no region of the GPU holds the address. lv1
/// finds the region by the page's address alone.
///
/// lv1 maps the reports of a slot with no context too, and CellGov refuses
/// such a page. No source gives its bytes before the first context of the
/// slot. After a free, the refusal is wider than it must be: lv1's
/// destructor loads no address of the reports.
///
/// Facts: `lv1.gpu.context_destructor.report_addresses`.
pub(crate) fn region_page(
    gpu: &GpuState,
    storage: &GuestMemory,
    address: u64,
    shift: u32,
) -> Option<GpuRegionPage> {
    let region =
        regions(gpu).find(|r| address >= r.lpar_address && address - r.lpar_address < r.size)?;
    if shift > region.page_shift {
        return Some(GpuRegionPage::Lv1(WRITE_HTAB_GPU_PAGE_SIZE_R3));
    }
    if !holds_gpu_memory(storage) {
        return Some(GpuRegionPage::Refused(
            "a valid entry whose page lies in a GPU region, in an address space with no GPU memory",
        ));
    }
    let offset = address - region.lpar_address;
    if region.real == GPU_KEPT_AREA_REAL {
        let slots = 0..GPU_CONTEXT_SLOTS;
        let mut empty = slots.filter(|slot| !gpu.contexts().contains_key(slot));
        if empty.any(|slot| u64::from(slot) == offset / GPU_REPORTS_BYTES) {
            return Some(GpuRegionPage::Refused(
                "a valid entry whose page lies in the reports of a GPU context slot with no context",
            ));
        }
    }
    Some(GpuRegionPage::Real(region.real + offset))
}

/// The real addresses of the pages that a page table entry can map in the
/// region of `device`.
///
/// An entry holds only the page of a real address, and the region of device
/// 2 does not start at one.
pub(super) fn device_pages(device: u64) -> Option<Range<u64>> {
    let page = 1 << SMALL_PAGE_LOG2;
    let first = gpu_device_real(device)? / page * page;
    Some(first..first + gpu_device_bytes(device)?)
}

#[cfg(test)]
#[path = "tests/region_page_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/region_page_tests.rs"]
mod tests;

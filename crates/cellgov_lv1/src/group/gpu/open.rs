//! Hypercall 210, `gpu_open`: lv1 opens the GPU for the calling
//! partition.
//!
//! The handler answers the call at 4.93; see [`cellgov_ps3_abi::lv1::gpu`].

use cellgov_diag::Gap;
use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::GPU_OPEN;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_open_handler, DEFAULT_BOOT_MODE, DEFAULT_RSX_ENABLE, GPU_OPEN_BOOT_MODE_MAX,
    GPU_OPEN_BOOT_MODE_R3, GPU_OPEN_BUSY_R3, GPU_OPEN_DISABLED_R3, GPU_OPEN_REGION_SIZES,
    GPU_OPEN_RSX_ENABLE_MIN,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::{outlet, storage, GpuChange};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::memory::allocator::{CounterDraw, HeldRegions};
use crate::group::memory::MemoryChange;
use crate::group::state::GroupStates;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_OPEN,
    name: "gpu_open",
    cost: None,
    handler: |request, input| {
        let mut opened = open_gpu(request, input.firmware, DEFAULT_SETTINGS, input.groups);
        if let HypercallDisposition::Answered(answer) = &mut opened {
            if answer.r3 == zero_extended(LV1_SUCCESS) {
                if let Err(missing) = outlet::open(answer, input) {
                    return missing.refusal(request);
                }
            }
        }
        storage::with_writes(opened, None, request, input.storage)
    },
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_open at a firmware whose lv1 handler is not read");

/// The call with a `sys.boot.gos` of 3.
const BOOT_MODE_3: UnmodelledError = UnmodelledError::new(
    "a gpu_open with a sys.boot.gos of 3, which sets an lv1 GPU state word that the model does \
     not keep",
);

/// The first call with a `sys.lv1.rsxenable` below 2.
///
/// The open function fails before it stores the owner word
/// [OFW-4.93 lv1 a:0x20C594] [OFW-4.93 lv1 a:0x20C5C4]. The handler then
/// finds the first-open byte set and the owner word at 255, and goes to a
/// print path that does not return [OFW-4.93 lv1 a:0x20EB58-0x20EB74]
/// [OFW-4.93 lv1 a:0x20EC5C-0x20EC8C].
const FIRST_OPEN_DISABLED: UnmodelledError = UnmodelledError::new(
    "a first gpu_open with a sys.lv1.rsxenable below 2, which stops lv1 on its print path",
);

/// The call at a firmware whose region counter no source gives.
const NO_COUNTER: UnmodelledError =
    UnmodelledError::new("a gpu_open at a firmware with an unknown region counter");

/// The logical partition addresses of the regions that lv1 mapped in the
/// partition when it opened the GPU.
///
/// See [`GPU_OPEN_REGION_SIZES`] for the size of each region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuRegions {
    /// The local memory that the partition can allocate.
    pub local_memory: u64,
    /// The area of lv1's own memory.
    pub lv1_area: u64,
    /// The area in the end of the local memory that lv1 keeps.
    pub kept_area: u64,
    /// The area of the GPU's registers.
    pub register_area: u64,
}

impl GpuRegions {
    /// The address of each region.
    pub(crate) fn addresses(self) -> [u64; 4] {
        let Self {
            local_memory,
            lv1_area,
            kept_area,
            register_area,
        } = self;
        [local_memory, lv1_area, kept_area, register_area]
    }
}

/// Fields 1 to 4: the addresses of the local memory, the lv1 area, the
/// kept area and the register area.
impl LaneValue for GpuRegions {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.local_memory);
        lanes.lane(2, 0, self.lv1_area);
        lanes.lane(3, 0, self.kept_area);
        lanes.lane(4, 0, self.register_area);
    }
}

/// The GPU open that the partition holds.
///
/// lv1's constructor keeps r3 of the open at +8 of the GPU object
/// [OFW-4.93 lv1 a:0x20BE2C]. CellGov's hypervisor runs one partition,
/// so the state keeps no partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuOpen {
    /// The r3 of the open, which the GPU object keeps.
    pub r3: u64,
}

/// Field 1: the r3 of the open.
impl LaneValue for GpuOpen {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.r3);
    }
}

/// The values in lv1's settings table that `gpu_open` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GpuSettings {
    /// The value of `sys.boot.gos`.
    pub(crate) boot_mode: u64,
    /// The value of `sys.lv1.rsxenable`.
    pub(crate) rsx_enable: u64,
}

/// The values of lv1's default text, which the model takes as the table.
pub(crate) const DEFAULT_SETTINGS: GpuSettings = GpuSettings {
    boot_mode: DEFAULT_BOOT_MODE,
    rsx_enable: DEFAULT_RSX_ENABLE,
};

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Maps the regions of a new GPU open. The result holds the regions and
/// the last value that they took from the partition's region counter.
fn map_regions(groups: &GroupStates, firmware: &str) -> Result<(GpuRegions, u64), UnmodelledError> {
    let mut draw = CounterDraw::of(groups.memory().regions(), firmware).ok_or(NO_COUNTER)?;
    let held = HeldRegions::of(groups);
    let mut map = |size| {
        draw.place(size, &held)
            .map_err(|missing| UnmodelledError::new(missing.what()))
    };
    let [local_memory, lv1_area, kept_area, register_area] = GPU_OPEN_REGION_SIZES;
    let local_memory = map(local_memory)?.address;
    let lv1_area = map(lv1_area)?.address;
    let kept_area = map(kept_area)?.address;
    let last = map(register_area)?;
    let regions = GpuRegions {
        local_memory,
        lv1_area,
        kept_area,
        register_area: last.address,
    };
    Ok((regions, last.counter))
}

/// The part that an open lacks; see [`storage`].
const CHANNEL_REGISTERS: Gap =
    unmodelled("the registers of a GPU channel that never had a context");

/// Opens the GPU for the calling partition (hypercall 210).
///
/// The answer clears r4 through r10. On success, r3 is zero. The answer
/// then carries the calling partition's open and its regions, which take
/// values of the partition's region counter. The registered handler adds
/// the open's irq outlets and lv1's writes in the region of device 1.
/// See [`cellgov_ps3_abi::lv1::gpu`] for the check order and r3 values.
///
/// The model makes these assumptions:
/// - lv1's settings table holds the values of lv1's default text. This
///   is true when lv1's loader block is present, its first word is above
///   9, and its first text names none of `sys.ac.sd`,
///   `sys.lv1.rsxenable` and `sys.boot.gos`.
/// - lv1's GPU state word holds 0 or 1.
/// - The partition's word is less than 16, and its slot holds no object
///   until the first open.
/// - The allocation of the GPU object gives an object.
/// - The model has no close operation, so a state with no open is a state before lv1's
///   first open. lv1's first-open byte is set in that state.
///
/// lv1's first open also runs the GPU start function. The model keeps no
/// state of that function.
///
/// # Errors
///
/// The call produces a refusal disposition in these cases:
///
/// - No lv1 image read shows the handler for `firmware`.
/// - `sys.boot.gos` is 3.
/// - `sys.lv1.rsxenable` is below 2 and the partition does not hold the GPU open. lv1 does not return from this call.
/// - No source gives the region counter for `firmware`, or [`CounterDraw::place`] gives a region no address.
pub(crate) fn open_gpu(
    request: &HypercallRequest,
    firmware: Option<&str>,
    settings: GpuSettings,
    groups: &GroupStates,
) -> HypercallDisposition {
    let state = groups.gpu();
    let Some(firmware) = firmware.filter(|fw| gpu_open_handler(fw).is_some()) else {
        return UNREAD_FIRMWARE.refusal(request);
    };
    if settings.boot_mode > GPU_OPEN_BOOT_MODE_MAX {
        return lv1_answer(GPU_OPEN_BOOT_MODE_R3);
    }
    if settings.boot_mode == GPU_OPEN_BOOT_MODE_MAX {
        return BOOT_MODE_3.refusal(request);
    }
    if settings.rsx_enable < GPU_OPEN_RSX_ENABLE_MIN {
        if state.gpu_open().is_none() {
            return FIRST_OPEN_DISABLED.refusal(request);
        }
        return lv1_answer(GPU_OPEN_DISABLED_R3);
    }
    if state.gpu_open().is_some() {
        return lv1_answer(GPU_OPEN_BUSY_R3);
    }
    let (regions, counter) = match map_regions(groups, firmware) {
        Ok(mapped) => mapped,
        Err(unmodelled) => return unmodelled.refusal(request),
    };
    let mut answer =
        HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []).assuming(CHANNEL_REGISTERS);
    answer.push_change(GpuChange::Opened {
        open: GpuOpen { r3: request.r(3) },
        regions,
    });
    answer.push_change(MemoryChange::CounterTaken(counter));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/open_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/open_console_tests.rs"]
mod console_tests;

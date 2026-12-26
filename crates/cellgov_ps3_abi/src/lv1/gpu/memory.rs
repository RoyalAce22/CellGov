//! The memory that lv1 gives a partition through `gpu_memory_allocate`,
//! and the regions that lv1 maps when it opens the GPU.
//!
//! One call takes a share of five resources. lv1 divides each resource
//! into units, and gives a share the first free run of units that is long
//! enough.
//!
//! Facts: `hcall:gpu_memory_allocate`, `topic:lv1.gpu.memory_manager`,
//! `topic:lv1.gpu.memory_unit_map`.

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE};

/// The handler of hypercall 214 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuMemoryAllocateHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_memory_allocate` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_MEMORY_ALLOCATE_HANDLERS: &[GpuMemoryAllocateHandler] = &[GpuMemoryAllocateHandler {
    firmware: "4.93",
    handler: 0x20EC9C,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_memory_allocate_handler(firmware: &str) -> Option<&'static GpuMemoryAllocateHandler> {
    GPU_MEMORY_ALLOCATE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The size of the GPU's local memory in bytes
/// [OFW-4.93 lv1 a:0x219360-0x21936C].
pub const GPU_LOCAL_MEMORY_BYTES: u64 = 0x1000_0000;

/// The size of the end of the local memory that lv1 keeps for itself
/// [OFW-4.93 lv1 a:0x20EF44].
pub const GPU_LOCAL_MEMORY_KEPT_BYTES: u64 = 0x20_0000;

/// The size of the local memory that a partition can allocate. A call
/// with a size of 0 asks for this size [OFW-4.93 lv1 a:0x20EF44-0x20EF4C].
pub const GPU_ALLOCATABLE_BYTES: u64 = GPU_LOCAL_MEMORY_BYTES - GPU_LOCAL_MEMORY_KEPT_BYTES;

/// One resource of `gpu_memory_allocate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuMemoryResource {
    /// The amount of an argument that one unit stands for.
    pub unit: u64,
    /// The count of units that lv1 can give.
    pub units: u32,
}

impl GpuMemoryResource {
    /// The count of units that lv1 takes for the argument `amount`.
    ///
    /// lv1 rounds a part of a unit down and keeps the low 32 bits of the
    /// quotient, so an amount below one unit takes no unit.
    pub const fn units_for(&self, amount: u64) -> u32 {
        (amount / self.unit) as u32
    }
}

/// The resources that r3 to r7 of `gpu_memory_allocate` ask for, in that
/// order.
///
/// - r3 is the size in the local memory.
/// - r4 is an amount of a resource whose size lv1 reads from GPU register
///   0x100320. No image read gives that value. The console capture
///   [`GPU_MEMORY_LIMITS_CAPTURE`] gives the count of units.
/// - r5, r6 and r7 are amounts of resources whose sizes lv1 holds.
///
/// [PS3DEVWIKI-HV-SYSCALL-REF s:lv1_gpu_memory_allocate] The largest r4 to r7 that lv1 accepts are 512 kB, 3075 kB, 15 and 8.
///
/// Facts: `topic:lv1.gpu.memory_manager`,
/// `lv1.gpu.gpu_memory_allocate.7`, `lv1.gpu.gpu_memory_allocate.8`.
pub const GPU_MEMORY_RESOURCES: [GpuMemoryResource; 5] = [
    GpuMemoryResource {
        unit: 0x10_0000,
        units: (GPU_ALLOCATABLE_BYTES / 0x10_0000) as u32,
    },
    GpuMemoryResource {
        unit: 0x400,
        units: 0x200,
    },
    GpuMemoryResource {
        unit: 0x1000,
        units: 0x300,
    },
    GpuMemoryResource { unit: 1, units: 15 },
    GpuMemoryResource { unit: 1, units: 8 },
];

/// The ID in the microtest suite of the console capture of the GPU
/// memory that a game gets.
///
/// The probe sends LV2 syscall 668, and the kernel sends the amounts of
/// that call to `gpu_memory_allocate`.
pub const GPU_MEMORY_LIMITS_CAPTURE: &str = "lv2_rsx_memory_limits";

/// The count of allocations that a partition can hold at one time
/// [OFW-4.93 lv1 a:0x212188-0x2121FC].
pub const GPU_MEMORY_SLOTS: u32 = 16;

/// The memory handle that `gpu_memory_allocate` returns in r4 for the
/// allocation in slot `slot` [OFW-4.93 lv1 a:0x21238C-0x2123A0].
pub const fn gpu_memory_handle(slot: u32) -> u64 {
    (slot ^ GPU_MEMORY_HANDLE_WORD) as u64
}

/// The word that a memory handle combines with its slot.
const GPU_MEMORY_HANDLE_WORD: u32 = 0x5A5A_5A5A;

/// The slot that the low word of `handle` names, which can be above the
/// last slot [OFW-4.93 lv1 a:0x20F9D0] [OFW-4.93 lv1 a:0x211608-0x211628].
///
/// lv1 reads only the low word.
pub const fn gpu_memory_handle_slot(handle: u64) -> u32 {
    handle as u32 ^ GPU_MEMORY_HANDLE_WORD
}

/// The r3 of `gpu_memory_allocate` for each failure at 4.93:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x20F010-0x20F018].
///
/// The failures are:
/// - the partition holds no GPU open;
/// - each slot holds an allocation;
/// - the size is not a multiple of 1 MB;
/// - a resource has no free run of units that is long enough.
pub const GPU_MEMORY_ALLOCATE_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The sizes of the regions that lv1 maps in the partition when it opens
/// the GPU, in the order that the regions take their counter values.
///
/// 1. The local memory that the partition can allocate
///    [OFW-4.93 lv1 a:0x211B6C-0x211B98].
/// 2. An area of lv1's own memory [OFW-4.93 lv1 a:0x211BD0-0x211BE4].
/// 3. An area in the end of the local memory that lv1 keeps
///    [OFW-4.93 lv1 a:0x211BF4-0x211C08].
/// 4. An area of the GPU's registers [OFW-4.93 lv1 a:0x21CC00-0x21CC34].
///
/// Two console captures agree with the count. The regions that the kernel
/// maps before and after its open leave four counter values between them.
///
/// Facts: `topic:lv1.gpu.open_regions`,
/// `topic:lv1.gpu.4_93_kernel_s_calls_of_gpu_open`,
/// `lv1.device_bus.mmio_address_function.9`,
/// `lv1.spe.type_0_boot_area_counters`.
pub const GPU_OPEN_REGION_SIZES: [u64; 4] = [GPU_ALLOCATABLE_BYTES, 0xC000, 0x4_0000, 0x2_0000];

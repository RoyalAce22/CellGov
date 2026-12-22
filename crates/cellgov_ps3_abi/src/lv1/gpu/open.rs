//! The facts of `gpu_open`: the handler and its checks.
//!
//! The handler keeps r3 and does these steps:
//! 1. For a GPU state word above 1, it returns 0 and does nothing else.
//! 2. It looks up `sys.boot.gos` in lv1's settings table
//!    ([`settings`](super::settings)), with
//!    [`DEFAULT_BOOT_MODE`](super::DEFAULT_BOOT_MODE) as the default. A
//!    value above [`GPU_OPEN_BOOT_MODE_MAX`] gets
//!    [`GPU_OPEN_BOOT_MODE_R3`]. The value 3 sets the state word to 1.
//! 3. It takes a lock and calls the open function with r3 and a word of
//!    the calling partition.
//! 4. When the first-open byte is set, it clears the byte and starts the
//!    GPU. The image sets the byte. An owner above 15 or an empty slot
//!    goes to a print path, and lv1 does not return from that path. A
//!    first call that fails the `sys.lv1.rsxenable` check goes to the
//!    print path, because the owner word keeps [`GPU_NO_OWNER`].
//! 5. It releases the lock and returns the open function's r3. r4 to r10
//!    return 0.
//!
//! The open function does these steps. The first failure is the answer:
//! 1. It looks up `sys.lv1.rsxenable` with no default. A value below
//!    [`GPU_OPEN_RSX_ENABLE_MIN`] gets [`GPU_OPEN_DISABLED_R3`].
//! 2. It looks up `sys.lv1.rsxdebug`, with 0 as the default.
//! 3. An owner word other than [`GPU_NO_OWNER`] gets [`GPU_OPEN_BUSY_R3`].
//! 4. It stores the partition's word in the owner word. A word not below
//!    [`GPU_SLOTS`], or a slot of the GPU object table that holds an
//!    object, gets [`GPU_OPEN_SLOT_R3`].
//! 5. It allocates a GPU object and puts it in the word's slot.
//! 6. It returns 0.
//!
//! No read shows a GPU state word other than 0 or 1. The answer does not
//! depend on r3, because the owner word and the table slot do not depend
//! on it.
//!
//! Facts: `docs/reference/facts/lv1/gpu.md`, sections `gpu_open`,
//! `The open function`, `The GPU object table`, `The GPU state word` and
//! ``The 4.93 kernel's calls of `gpu_open` ``.

use crate::lv1::status::{zero_extended, LV1_BUSY, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The handler of hypercall 210 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuOpenHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_open` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 210 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const GPU_OPEN_HANDLERS: &[GpuOpenHandler] = &[GpuOpenHandler {
    firmware: "4.93",
    handler: 0x20E908,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_open_handler(firmware: &str) -> Option<&'static GpuOpenHandler> {
    GPU_OPEN_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The greatest `sys.boot.gos` value that the handler takes
/// [OFW-4.93 lv1 a:0x20E964].
pub const GPU_OPEN_BOOT_MODE_MAX: u64 = 3;

/// The r3 of `gpu_open` for a `sys.boot.gos` value above
/// [`GPU_OPEN_BOOT_MODE_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// zero-extended [OFW-4.93 lv1 a:0x20EC24-0x20EC30].
pub const GPU_OPEN_BOOT_MODE_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The least `sys.lv1.rsxenable` value that the open function takes
/// [OFW-4.93 lv1 a:0x20C590-0x20C594].
pub const GPU_OPEN_RSX_ENABLE_MIN: u64 = 2;

/// The r3 for a `sys.lv1.rsxenable` value below
/// [`GPU_OPEN_RSX_ENABLE_MIN`]: `LV1_NO_ENTRY` (-6), zero-extended
/// [OFW-4.93 lv1 a:0x20C69C-0x20C6A4].
///
/// The handler returns it only when the first-open byte is clear.
///
/// Facts: `docs/reference/facts/lv1/gpu.md`, section `The open function`.
pub const GPU_OPEN_DISABLED_R3: u64 = zero_extended(LV1_NO_ENTRY);

/// The value of the GPU owner word while no partition holds the GPU open.
///
/// The open function compares the word with it [OFW-4.93 lv1 a:0x20C5B8].
///
/// Facts: `docs/reference/facts/lv1/gpu.md`, section `The open function`.
pub const GPU_NO_OWNER: u32 = 255;

/// The r3 when a partition holds the GPU open: `LV1_BUSY` (-9),
/// zero-extended [OFW-4.93 lv1 a:0x20C68C-0x20C694].
pub const GPU_OPEN_BUSY_R3: u64 = zero_extended(LV1_BUSY);

/// The number of slots in lv1's GPU object table.
///
/// The open function takes a partition word of 15 or less
/// [OFW-4.93 lv1 a:0x20C5C0-0x20C5C8].
///
/// Facts: `docs/reference/facts/lv1/gpu.md`, section `The GPU object table`.
pub const GPU_SLOTS: u64 = 16;

/// The r3 for a partition word not below [`GPU_SLOTS`], or for a slot that
/// holds an object: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x20C5E0-0x20C5E8].
pub const GPU_OPEN_SLOT_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

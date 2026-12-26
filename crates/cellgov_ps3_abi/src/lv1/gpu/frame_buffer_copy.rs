//! The frame buffer copy of `gpu_context_attribute`: four operations that
//! set up, start, wait for and end a copy from main memory to the GPU's local
//! memory.
//!
//! Facts: `topic:lv1.gpu.frame_buffer_copy`.

use crate::lv1::status::{
    zero_extended, LV1_ACCESS_VIOLATION, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY, LV1_WRONG_STATE,
};

/// The operation that sets up the copy. The registers hold these values:
/// - r5: the logical partition address of the command buffer;
/// - r6: the size of the command buffer;
/// - r7: the I/O offset at which lv1 starts the FIFO of the context
///   [OFW-4.93 lv1 a:0x222C98-0x222CA8].
pub const GPU_ATTRIBUTE_COPY_SETUP: u32 = 0x600;

/// The operation that starts a copy [OFW-4.93 lv1 a:0x21140C-0x211444].
pub const GPU_ATTRIBUTE_COPY_START: u32 = 0x601;

/// The operation that waits for the end of a copy
/// [OFW-4.93 lv1 a:0x211448-0x211474].
pub const GPU_ATTRIBUTE_COPY_WAIT: u32 = 0x602;

/// The operation that ends the set-up. It returns 0 with no set-up too
/// [OFW-4.93 lv1 a:0x22239C-0x2223E8].
pub const GPU_ATTRIBUTE_COPY_END: u32 = 0x603;

/// The least size in r6 of [`GPU_ATTRIBUTE_COPY_SETUP`], and the count of
/// bytes that the memory region must hold from r5, whatever r6 is
/// [OFW-4.93 lv1 a:0x2229FC-0x222A50] [OFW-4.93 lv1 a:0x222AC0-0x222AD4].
pub const GPU_COPY_SETUP_BYTES: u64 = 0x20_0000;

/// The r3 of [`GPU_ATTRIBUTE_COPY_SETUP`] for an r6 below
/// [`GPU_COPY_SETUP_BYTES`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// zero-extended [OFW-4.93 lv1 a:0x222DF4-0x222E00].
pub const GPU_COPY_SETUP_SIZE_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of [`GPU_ATTRIBUTE_COPY_SETUP`] for an r5 that no memory region
/// holds: `LV1_NO_ENTRY` (-6), zero-extended
/// [OFW-4.93 lv1 a:0x222E20-0x222E2C].
pub const GPU_COPY_SETUP_NO_REGION_R3: u64 = zero_extended(LV1_NO_ENTRY);

/// The r3 of [`GPU_ATTRIBUTE_COPY_SETUP`] for a memory region with fewer than
/// [`GPU_COPY_SETUP_BYTES`] from r5 to its end: `LV1_ACCESS_VIOLATION` (-5),
/// zero-extended [OFW-4.93 lv1 a:0x222E04-0x222E10].
pub const GPU_COPY_SETUP_REGION_R3: u64 = zero_extended(LV1_ACCESS_VIOLATION);

/// The r3 of [`GPU_ATTRIBUTE_COPY_START`] and [`GPU_ATTRIBUTE_COPY_WAIT`]
/// with no set-up: `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x2225F0-0x2225FC] [OFW-4.93 lv1 a:0x2224B8-0x2224D0].
pub const GPU_COPY_NOT_SET_UP_R3: u64 = zero_extended(LV1_WRONG_STATE);

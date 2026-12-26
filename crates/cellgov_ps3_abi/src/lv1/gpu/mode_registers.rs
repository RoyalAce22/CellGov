//! The bits of a GPU context's system mode for which lv1 writes registers
//! of the GPU.
//!
//! Facts: `topic:lv1.gpu.context_side_effects`,
//! `topic:lv1.gpu.context_destructor`.

/// The bit of the system mode for which a new context lowers the count that
/// lv1 keeps for the registers from offset 0x407570, and its free raises it
/// [OFW-4.93 lv1 a:0x215048-0x215050] [OFW-4.93 lv1 a:0x215BB4-0x215BBC].
pub const GPU_CONTEXT_MODE_LOWERS_COUNT: u64 = 0x80;

/// The bit of the system mode for which a new context sets bit 0x40000000
/// of the register at offset 0x405018, and its free clears the bit
/// [OFW-4.93 lv1 a:0x215128-0x215144] [OFW-4.93 lv1 a:0x215AB4-0x215AD4].
pub const GPU_CONTEXT_MODE_SETS_405018: u64 = 0x100;

/// The bit of the system mode for which a new context raises the count that
/// lv1 keeps for the registers from offset 0x407570, and its free lowers it
/// [OFW-4.93 lv1 a:0x2150C0-0x2150C8] [OFW-4.93 lv1 a:0x215B40-0x215B48].
pub const GPU_CONTEXT_MODE_RAISES_COUNT: u64 = 0x200;

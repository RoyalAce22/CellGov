//! The registers of the GPU that lv1 writes for bits of a context's system
//! mode.
//!
//! lv1 writes these registers when it makes a context and when it frees
//! one. The GPU open writes the four registers from offset 0x407570. The
//! state holds only these writes. lv1 also gives the GPU a list of words at
//! the open [OFW-4.93 lv1 a:0x21D7EC-0x21D834]. No source shows whether that
//! list makes the GPU change these registers.

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::gpu::{
    GPU_CONTEXT_MODE_LOWERS_COUNT, GPU_CONTEXT_MODE_RAISES_COUNT, GPU_CONTEXT_MODE_SETS_405018,
};

/// What lv1 wrote for the system modes of the contexts. The default value is
/// the state after a GPU open.
///
/// Facts: `topic:lv1.gpu.context_side_effects`,
/// `topic:lv1.gpu.context_destructor`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuModeRegisters {
    /// The count that decides [`Self::bit_407570`]. It wraps at 32 bits.
    pub count: u32,
    /// Bit 0x8000000 of each of the four registers at the offsets 0x407570,
    /// 0x407578, 0x407580 and 0x407588. The open clears it
    /// [OFW-4.93 lv1 a:0x21EC34-0x21EC54].
    pub bit_407570: bool,
    /// Bit 0x40000000 of the register at offset 0x405018. The value is
    /// `None` until a context's system mode makes lv1 write the bit. No
    /// source shows the bit at the open.
    pub bit_405018: Option<bool>,
}

impl GpuModeRegisters {
    /// Raises the count, and sets the bit unless the count is then 0
    /// [OFW-4.93 lv1 a:0x21D230-0x21D248].
    fn raise(&mut self) {
        self.count = self.count.wrapping_add(1);
        if self.count != 0 {
            self.bit_407570 = true;
        }
    }

    /// Lowers the count, and clears the bit when the count is then 0
    /// [OFW-4.93 lv1 a:0x21D29C-0x21D2B4].
    fn lower(&mut self) {
        self.count = self.count.wrapping_sub(1);
        if self.count == 0 {
            self.bit_407570 = false;
        }
    }

    /// The registers after lv1 makes a context with `system_mode`. lv1 tests
    /// the bits in this order [OFW-4.93 lv1 a:0x214F40-0x214F60].
    pub(super) fn with_context(mut self, system_mode: u64) -> Self {
        if system_mode & GPU_CONTEXT_MODE_LOWERS_COUNT != 0 {
            self.lower();
        }
        if system_mode & GPU_CONTEXT_MODE_RAISES_COUNT != 0 {
            self.raise();
        }
        if system_mode & GPU_CONTEXT_MODE_SETS_405018 != 0 {
            self.bit_405018 = Some(true);
        }
        self
    }

    /// The registers after lv1 frees a context with `system_mode`. lv1 tests
    /// the bits in this order [OFW-4.93 lv1 a:0x2159C8-0x2159F4].
    ///
    /// lv1 clears the bit of the register at offset 0x405018 although
    /// another context can still have the mode that set it.
    pub(super) fn without_context(mut self, system_mode: u64) -> Self {
        if system_mode & GPU_CONTEXT_MODE_SETS_405018 != 0 {
            self.bit_405018 = Some(false);
        }
        if system_mode & GPU_CONTEXT_MODE_RAISES_COUNT != 0 {
            self.lower();
        }
        if system_mode & GPU_CONTEXT_MODE_LOWERS_COUNT != 0 {
            self.raise();
        }
        self
    }
}

/// Field 1 is the count, and field 2 is the bit of the registers from offset
/// 0x407570. Field 3 is 0 until lv1 writes the bit of the register at offset
/// 0x405018. It then is that bit plus 1.
impl LaneValue for GpuModeRegisters {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        let written = self.bit_405018.map_or(0, |bit| u64::from(bit) + 1);
        lanes.lane(1, 0, u64::from(self.count));
        lanes.lane(2, 0, u64::from(self.bit_407570));
        lanes.lane(3, 0, written);
    }
}

#[cfg(test)]
#[path = "tests/mode_registers_tests.rs"]
mod tests;

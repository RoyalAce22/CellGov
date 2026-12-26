//! What `gpu_attribute` keeps for the GPU: the display settings of the
//! heads and the words of the GPU registers from 0x88280.

use std::collections::BTreeMap;

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::gpu::{GPU_DISPLAY_OUTPUTS_AT_OPEN, GPU_HEADS};

/// The state that `gpu_attribute` changes. The default value is the state
/// after a GPU open.
///
/// Facts: `topic:lv1.gpu.display_object`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuDisplay {
    /// The output of each head, 0 or 1.
    pub outputs: [u32; GPU_HEADS],
    /// Whether a flip of each head in flip mode 1 or 3 reads GPU register
    /// 0x600808 of the head's output before lv1 sets a timer for the flip.
    pub flip_checks: [bool; GPU_HEADS],
    /// Whether the flips of the two heads are coupled.
    pub coupled: bool,
    /// The words that calls wrote in the GPU registers from 0x88280, by the
    /// index of the register.
    pub registers_88280: BTreeMap<u32, u32>,
}

impl Default for GpuDisplay {
    fn default() -> Self {
        Self {
            outputs: GPU_DISPLAY_OUTPUTS_AT_OPEN,
            flip_checks: [false; GPU_HEADS],
            coupled: false,
            registers_88280: BTreeMap::new(),
        }
    }
}

/// Fields 1 and 2 hold the output and the flip check of each head by its
/// index. Field 3 is the coupling. Field 4 holds each register word by its
/// index, with bit 32 set to mark a word that is present.
impl LaneValue for GpuDisplay {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        for (index, (&output, &check)) in (0..).zip(self.outputs.iter().zip(&self.flip_checks)) {
            lanes.lane(1, index, u64::from(output));
            lanes.lane(2, index, u64::from(check));
        }
        lanes.lane(3, 0, u64::from(self.coupled));
        for (&index, &word) in &self.registers_88280 {
            lanes.lane(4, u64::from(index), 1 << 32 | u64::from(word));
        }
    }
}

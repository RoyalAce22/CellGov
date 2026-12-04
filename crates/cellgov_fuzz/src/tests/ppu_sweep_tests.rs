use super::*;

use crate::mirror_checks::assert_sweep_covers;
use crate::registry::ppu_descriptors;

#[test]
fn the_sweep_runs_every_ppu_engine_and_strategy_once_past_the_smoke_set() {
    assert_sweep_covers(
        &PPU_SWEEP,
        [FuzzTarget::PpuInstruction, FuzzTarget::PpuSequence],
        ppu_descriptors().len() as u64,
    );
}

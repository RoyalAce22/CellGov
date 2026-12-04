use super::*;

use crate::mirror_checks::assert_sweep_covers;
use crate::registry::spu_descriptors;

#[test]
fn the_sweep_runs_every_spu_engine_and_strategy_once_past_the_smoke_set() {
    assert_sweep_covers(
        &SPU_SWEEP,
        [FuzzTarget::SpuInstruction, FuzzTarget::SpuSequence],
        spu_descriptors().len() as u64,
    );
}

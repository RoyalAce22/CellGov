//! A zero crossing of the decrementer between two instructions of one step.

use crate::SpuExecutionUnit;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit, YieldReason};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{event::TM, SPU_RD_EVENT_STAT, SPU_WR_DEC, SPU_WR_EVENT_MASK};
use cellgov_time::Budget;

use crate::test_asm::{il, rchcnt, rr_named, wrch};

const NOP: u32 = 0x4020_0000;
const STOP: u32 = 0;
const TARGET: u32 = 0x200;

/// Runs `look` in the step that loads `count`, after more than one interval
/// of the decrementer.
fn after_the_load(count: u32, look: u32) -> SpuExecutionUnit {
    let load = [
        il(4, TM),
        wrch(SPU_WR_EVENT_MASK, 4),
        il(5, TARGET),
        il(8, count),
        wrch(SPU_WR_DEC, 8),
    ];
    let program = [&load[..], &[NOP; 60], &[look, STOP]].concat();
    let mut unit = SpuExecutionUnit::new(UnitId::new(3));
    for (i, word) in program.iter().enumerate() {
        unit.state_mut().ls[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    let memory = GuestMemory::new(16);
    let ctx = ExecutionContext::new(&memory);
    let ended = unit.run_until_yield(Budget::new(100), &ctx, &mut Vec::new());
    assert_eq!(ended.yield_reason, YieldReason::Finished, "one step");
    unit
}

/// [CBEA p:147 s:9.11.1] an enabled event sets the count of SPU_RdEventStat to 1, and a bisled branches when that count is not 0.
#[test]
fn a_bisled_branches_on_the_count_that_a_rchcnt_at_its_cycle_returns() {
    for (count, seen) in [(0, 1), (0x7000, 0)] {
        let counted = after_the_load(count, rchcnt(2, SPU_RD_EVENT_STAT));
        assert_eq!(counted.state().reg_word(2), seen, "count {count}");
        let looked = after_the_load(count, rr_named("bisled", 6, 5, 0));
        let npc = looked.stop_registers().map(|stop| stop.npc);
        // The stop after the look is word 66, and the target holds a stop too.
        let stop = if seen == 1 { TARGET } else { 66 * 4 };
        assert_eq!(npc, Some(stop + 4), "count {count}");
    }
}

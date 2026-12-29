//! Which SPU steps publish a `ClockRead` effect: the steps whose result
//! depends on the tick they run at, through the decrementer.

use crate::SpuExecutionUnit;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{
    event::{S1, TM},
    SPU_RD_DEC, SPU_RD_EVENT_STAT, SPU_WR_DEC, SPU_WR_EVENT_ACK, SPU_WR_EVENT_MASK,
};
use cellgov_time::{Budget, GuestTicks};

use crate::test_asm::{rchcnt, rdch, rr_named, wrch};

const UNIT: UnitId = UnitId::new(3);
const NOP: u32 = 0x4020_0000;
const STOP: u32 = 0;

/// A unit that runs `words` from address 0. Its r10 holds Tm, and its r12
/// holds a count that no test exhausts.
fn unit_with(words: &[u32]) -> SpuExecutionUnit {
    let mut unit = SpuExecutionUnit::new(UNIT);
    let state = unit.state_mut();
    for (i, word) in words.iter().enumerate() {
        state.ls[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    state.set_reg_word_splat(10, TM);
    state.set_reg_word_splat(12, u32::MAX);
    unit
}

fn clock_reads_of_step(unit: &mut SpuExecutionUnit, budget: u64, at: u64) -> usize {
    let mem = GuestMemory::new(16);
    let ctx = ExecutionContext::new(&mem).with_current_tick(GuestTicks::new(at));
    let mut effects = Vec::new();
    unit.run_until_yield(Budget::new(budget), &ctx, &mut effects);
    effects
        .iter()
        .filter(|effect| **effect == Effect::ClockRead { source: UNIT })
        .count()
}

/// Runs the one-load step that starts the count, so the next step shows
/// what its own instructions read.
fn started(words: &[u32]) -> SpuExecutionUnit {
    let mut program = vec![wrch(SPU_WR_DEC, 12)];
    program.extend_from_slice(words);
    let mut unit = unit_with(&program);
    assert_eq!(
        clock_reads_of_step(&mut unit, 1, 1_000),
        1,
        "the load starts the count at the step's tick",
    );
    assert!(unit.state_mut().channels.decrementer.running());
    unit
}

#[test]
fn a_step_that_leaves_the_running_count_alone_does_not_read_the_clock() {
    let mut unit = started(&[NOP, NOP, STOP]);
    assert_eq!(clock_reads_of_step(&mut unit, 3, 2_000), 0);
}

#[test]
fn a_read_of_a_running_count_publishes_one_clock_read_per_step() {
    let mut unit = started(&[rdch(2, SPU_RD_DEC), rdch(3, SPU_RD_DEC), STOP]);
    assert_eq!(
        clock_reads_of_step(&mut unit, 3, 2_000),
        1,
        "the effect names the step, not the read",
    );
}

#[test]
fn a_load_of_the_count_reads_the_clock() {
    let mut unit = started(&[wrch(SPU_WR_DEC, 11), STOP]);
    assert_eq!(clock_reads_of_step(&mut unit, 2, 2_000), 1);
}

#[test]
fn a_read_of_a_stopped_count_does_not_read_the_clock() {
    let mut unit = unit_with(&[rdch(2, SPU_RD_DEC), STOP]);
    assert!(!unit.state_mut().channels.decrementer.running());
    assert_eq!(clock_reads_of_step(&mut unit, 2, 2_000), 0);
}

fn event_status_look_reads(mask: u32, expected: usize) {
    let mut unit = started(&[rchcnt(2, SPU_RD_EVENT_STAT), STOP]);
    unit.state_mut().channels.event_mask = mask;
    assert_eq!(
        clock_reads_of_step(&mut unit, 2, 2_000),
        expected,
        "event status look, mask {mask:#x}",
    );
}

#[test]
fn a_look_at_the_event_status_with_tm_enabled_reads_the_clock() {
    event_status_look_reads(TM, 1);
}

#[test]
fn a_look_at_the_event_status_with_tm_masked_does_not() {
    event_status_look_reads(S1, 0);
}

/// [CBEA p:147 s:9.11.1] a read of the event status sets the count to 0, and an enabled event sets it to 1.
#[test]
fn a_look_at_the_event_status_with_tm_pending_reads_the_clock_if_tm_can_change_its_result() {
    // At the count 1, only the rdch changes the count. The count that it
    // leaves depends on whether the next crossing comes before or after it. A
    // masked Tm sets no count.
    let rows = [
        ("bisled", rr_named("bisled", 6, 5, 0), TM, true, 0),
        ("bisled", rr_named("bisled", 6, 5, 0), TM, false, 1),
        ("rchcnt", rchcnt(2, SPU_RD_EVENT_STAT), TM, true, 0),
        ("rchcnt", rchcnt(2, SPU_RD_EVENT_STAT), TM, false, 1),
        ("rdch", rdch(2, SPU_RD_EVENT_STAT), TM, true, 1),
        ("rdch", rdch(2, SPU_RD_EVENT_STAT), TM, false, 1),
        ("rdch", rdch(2, SPU_RD_EVENT_STAT), 0, false, 0),
    ];
    for (name, word, mask, counted, reads) in rows {
        let mut unit = started(&[word, STOP]);
        let channels = &mut unit.state_mut().channels;
        channels.set_event_state(TM, mask);
        channels.event_count = counted;
        // The step runs only the look.
        let seen = clock_reads_of_step(&mut unit, 1, 2_000);
        assert_eq!(seen, reads, "{name}, mask {mask:#x}, counted: {counted}");
    }
}

#[test]
fn a_mask_write_and_an_acknowledgment_read_the_clock_while_tm_can_rise() {
    for word in [wrch(SPU_WR_EVENT_MASK, 10), wrch(SPU_WR_EVENT_ACK, 10)] {
        let mut unit = started(&[word, STOP]);
        assert_eq!(clock_reads_of_step(&mut unit, 2, 2_000), 1, "{word:#x}");
    }
}

#[test]
fn the_step_whose_entry_finds_the_zero_crossing_reads_the_clock() {
    let mut unit = started(&[wrch(SPU_WR_DEC, 11), rchcnt(2, SPU_RD_EVENT_STAT), STOP]);
    unit.state_mut().set_reg_word_splat(11, 1);
    assert_eq!(clock_reads_of_step(&mut unit, 1, 2_000), 1, "the load");
    unit.state_mut().channels.event_mask = TM;
    // The count of 1 passed zero long before this tick, so the entry
    // raises Tm and the count look sees it already pending.
    assert_eq!(clock_reads_of_step(&mut unit, 2, 1_000_000), 1);
    assert_ne!(unit.state_mut().channels.pending_events & TM, 0);
}

/// [CBEA p:155 s:9.11.4] an acknowledgment resets a pending event, so it clears a crossing before the write and keeps one after it.
#[test]
fn an_acknowledgment_of_a_pending_tm_reads_the_clock() {
    // The ack with r10 = Tm stops the count only while Tm is masked.
    for (mask, runs) in [(0, false), (TM, true)] {
        let mut unit = started(&[wrch(SPU_WR_EVENT_ACK, 10), STOP]);
        unit.state_mut().channels.set_event_state(TM, mask);
        let reads = clock_reads_of_step(&mut unit, 2, 2_000);
        assert_eq!(reads, 1, "mask {mask:#x}");
        assert_eq!(unit.state_mut().channels.decrementer.running(), runs);
    }
}

fn interrupt_check_reads(mask: u32, expected: usize) {
    let mut unit = started(&[NOP, STOP]);
    let state = unit.state_mut();
    state.channels.event_mask = mask;
    state.set_interrupts_enabled(true);
    assert_eq!(
        clock_reads_of_step(&mut unit, 2, 2_000),
        expected,
        "interrupt check, mask {mask:#x}",
    );
}

#[test]
fn an_interrupt_check_with_tm_enabled_reads_the_clock() {
    interrupt_check_reads(TM, 1);
}

#[test]
fn an_interrupt_check_with_tm_masked_does_not() {
    interrupt_check_reads(S1, 0);
}

//! The guest time that the runtime gives to a register word that moves
//! with it. A load gets the start of its step, and a store gets the tick of
//! its commit.

use std::cell::RefCell;
use std::rc::Rc;

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, RegisterStore, RegisterTick, RegisterWord,
};
use cellgov_time::{Budget, InstructionCost};

use crate::runtime::Runtime;

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const START: u64 = SPAN.0 + 0x10;
const PASSED: u64 = SPAN.0 + 0x14;
const READER: u64 = 0x8000;

/// A store to the start word keeps the time of the store in it.
fn start(words: &mut [RegisterWord], _: usize, _: RegisterStore, dma: DmaView<'_>) -> bool {
    words[0] = RegisterWord::known(dma.tick().0 as u32);
    true
}

/// The second word is the number of ticks since the start.
fn passed(words: &[RegisterWord], tick: RegisterTick) -> Option<(usize, u32)> {
    let started = u64::from(words[0].value);
    Some((1, tick.0.saturating_sub(started) as u32))
}

/// Charges `cost` ticks for each step. It records the moving word at the
/// start of each step, and its first step stores to the start word when
/// `starts`.
#[derive(Clone)]
struct Unit {
    id: UnitId,
    cost: u64,
    starts: bool,
    seen: Rc<RefCell<Vec<u32>>>,
}

impl ExecutionUnit for Unit {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        _budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let (_, bytes) = ctx.memory().register_read(PASSED, READER).unwrap();
        if self.starts && self.seen.borrow().is_empty() {
            effects.push(Effect::shared_write(
                ByteRange::new(GuestAddr::new(START), 4).unwrap(),
                WritePayload::new(vec![0, 0, 0, 1]),
                self.id,
                ctx.current_tick(),
            ));
        }
        let word = u32::from_be_bytes(bytes.try_into().unwrap());
        self.seen.borrow_mut().push(word);
        ExecutionStepResult::yielded(
            YieldReason::BudgetExhausted,
            InstructionCost::new(self.cost),
        )
    }

    fn snapshot(&self) {}
}

#[test]
fn a_load_gets_the_moving_word_at_its_own_units_clock_after_the_commit_of_the_start() {
    let mut memory = GuestMemory::new(0x1000);
    memory.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    let words = [START, PASSED].map(|real| (real, RegisterWord::known(0)));
    memory.declare_registers(&words, start).unwrap();
    memory
        .declare_register_reader(PASSED, READER, u32::MAX, None)
        .unwrap();
    memory.declare_register_clock(PASSED, passed).unwrap();
    let mut rt = Runtime::new(memory, Budget::new(1), 100);
    let [starter, other] = [(100, true), (30, false)].map(|(cost, starts)| {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let unit_seen = Rc::clone(&seen);
        rt.registry_mut().register_with(move |id| Unit {
            id,
            cost,
            starts,
            seen: unit_seen,
        });
        seen
    });
    for _ in 0..10 {
        let mut step = rt.step().unwrap();
        rt.commit_step(&mut step).unwrap();
    }
    // The store of the first unit's first step commits at tick 100. That
    // unit's steps start at the ticks 0, 100 and 200. The other unit's
    // steps start at 0 to 180, one for each 30 ticks.
    assert_eq!(*starter.borrow(), [0, 0, 100]);
    assert_eq!(*other.borrow(), [0, 0, 0, 0, 20, 50, 80]);
}

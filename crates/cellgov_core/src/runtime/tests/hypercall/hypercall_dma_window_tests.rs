use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, SaveRestore, UnitStatus, YieldReason,
};
use cellgov_lv1::{HypercallAnswer, HypercallRequest};
use cellgov_mem::{DmaWindow, DmaWindowChange, GuestMemory, PageSize, Region};
use cellgov_time::{Budget, GuestTicks};

use crate::runtime::Runtime;

#[derive(Clone)]
pub(super) struct Idle {
    pub(super) id: UnitId,
}

impl ExecutionUnit for Idle {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        Some(SaveRestore { srr0: 4, srr1: 0 })
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget)
    }

    fn snapshot(&self) {}
}

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

pub(super) fn request(unit: UnitId) -> HypercallRequest {
    HypercallRequest {
        unit,
        number: 0,
        inputs: [0; 8],
        pc: 0,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

fn answer(changes: &[DmaWindowChange]) -> HypercallAnswer {
    let mut answer = HypercallAnswer::success([]);
    answer.dma_windows.extend_from_slice(changes);
    answer
}

#[test]
fn the_runtime_applies_the_window_changes_of_an_answer_to_the_callers_memory() {
    let memory =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    let mut rt = Runtime::new(memory, Budget::new(4), 100);
    let unit = rt.register_unit_with(|id| Idle { id });
    let none = rt.memory.content_hash();
    // One mapping over two memory regions: the second window starts at the
    // next bus address, and its real address does not follow the first's.
    let next = DmaWindow {
        bus_address: WINDOW.bus_address + WINDOW.length,
        real: 0x3000,
        ..WINDOW
    };
    let maps = [WINDOW, next].map(DmaWindowChange::Map);
    rt.apply_hypercall_answer(&request(unit), answer(&maps));
    assert_eq!(
        rt.memory.dma_windows().copied().collect::<Vec<_>>(),
        [WINDOW, next]
    );
    assert_ne!(rt.memory.content_hash(), none);
    let unmap = DmaWindowChange::Unmap {
        bus: 1,
        device: 1,
        bus_address: WINDOW.bus_address,
        length: WINDOW.length + next.length,
    };
    rt.apply_hypercall_answer(&request(unit), answer(&[unmap]));
    assert_eq!(rt.memory.dma_windows().count(), 0);
    assert_eq!(rt.memory.content_hash(), none);
}

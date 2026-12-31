//! A stop at the FIFO of a GPU context ends the scenario run by name.

use super::*;
use cellgov_core::{GpuCommandStop, RefusedGpuCommand};
use cellgov_effects::{Effect, WritePayload};
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, SaveRestore,
    UnitStatus, YieldReason,
};
use cellgov_lv1::install_gpu_memory;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv1::call::GPU_OPEN;
use cellgov_ps3_abi::lv1::gpu::{gpu_fifo_words_real, GPU_UNUSED_CHANNEL_WORD};
use cellgov_time::{Budget, GuestTicks, InstructionCost};

/// Opens the GPU, and then stores to `PUT` of a slot with no context.
#[derive(Clone)]
struct EarlyKick {
    id: UnitId,
    opened: bool,
}

impl ExecutionUnit for EarlyKick {
    type Snapshot = bool;

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        if self.opened {
            let put = ByteRange::new(GuestAddr::new(gpu_fifo_words_real(0)), 4).expect("a range");
            let bytes = WritePayload::from_slice(&[0, 0, 0x10, 0]);
            effects.push(Effect::shared_write(put, bytes, self.id, GuestTicks::ZERO));
            return ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget);
        }
        self.opened = true;
        ExecutionStepResult {
            yield_reason: YieldReason::Syscall,
            consumed_cost: InstructionCost::new(budget.raw()),
            local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(0x200, 0, 1),
            fault: None,
            syscall_args: Some([GPU_OPEN, 0, 0, 0, 0, 0, 0, 0, 0]),
        }
    }

    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        Some(SaveRestore {
            srr0: 0x204,
            srr1: 0,
        })
    }

    fn snapshot(&self) -> bool {
        self.opened
    }
}

#[test]
fn a_store_to_put_of_a_slot_with_no_context_ends_the_run_as_gpu_command_refused() {
    let fixture = ScenarioFixture::builder()
        .memory_size(0x1000)
        .budget(Budget::new(1))
        .max_steps(10)
        .seed_memory(|mem| install_gpu_memory(mem, "4.93").expect("the GPU's memory"))
        .register(|rt| {
            rt.set_hypervisor_firmware("4.93");
            rt.register_unit_with(|id| EarlyKick { id, opened: false });
        })
        .build();
    let result = run(fixture);
    assert_eq!(
        result.outcome,
        ScenarioOutcome::GpuCommandRefused(RefusedGpuCommand {
            slot: 0,
            get: GPU_UNUSED_CHANNEL_WORD,
            stop: GpuCommandStop::WordStore {
                address: gpu_fifo_words_real(0),
                length: 4,
            },
        })
    );
    assert_eq!(result.steps_taken, 2);
}

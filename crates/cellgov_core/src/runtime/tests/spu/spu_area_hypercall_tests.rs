//! The hypercalls that give an SPU to a logical SPE and take it back change
//! the hashed state of the SPU's area at their own commit.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, SaveRestore,
    UnitStatus, YieldReason,
};
use cellgov_lv1::{shadow_storage, EventReceivePort, InterruptChange};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::{DESTRUCT_LOGICAL_SPE, ENABLE_LOGICAL_SPE};
use cellgov_ps3_abi::lv1::spe::{game_os_spe_by_id, LOGICAL_SPE_TYPE_0};
use cellgov_time::{Budget, InstructionCost};

use super::super::spu_privilege_1::tests::{construct_space, enabled, open_stopped_spu, SPU};
use super::*;

/// A type 0 SPE of the 4.93 kernel's boot.
const SPE: u64 = 40;

/// A PPE thread that makes one hypercall in each step.
#[derive(Clone)]
struct Caller {
    id: UnitId,
    calls: Vec<[u64; 9]>,
}

impl ExecutionUnit for Caller {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        if self.calls.is_empty() {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }

    fn ppe_thread(&self) -> Option<u8> {
        Some(0)
    }

    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        Some(SaveRestore {
            srr0: 0x104,
            srr1: 0,
        })
    }

    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        ExecutionStepResult {
            yield_reason: YieldReason::Syscall,
            consumed_cost: InstructionCost::new(1),
            local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(0x100, 0, 1),
            fault: None,
            syscall_args: Some(self.calls.remove(0)),
        }
    }

    fn snapshot(&self) {}
}

#[test]
fn the_commit_of_an_enable_or_a_destruct_leaves_no_change_of_the_area_for_a_later_commit() {
    let boot_call = game_os_spe_by_id("4.93", SPE).unwrap();
    assert_eq!(boot_call.spe_type, LOGICAL_SPE_TYPE_0);
    let memory = GuestMemory::from_regions(vec![shadow_storage()]).unwrap();
    let mut rt = Runtime::new(memory, Budget::new(1), 10);
    rt.set_hypervisor_firmware("4.93");
    open_stopped_spu(&mut rt);
    construct_space(&mut rt);
    let constructed = enabled(SPE).swap_remove(0);
    rt.hypervisor.apply_change_unchecked(constructed.into());
    for outlet in boot_call.outlets {
        let port = InterruptChange::OutletConstructed(EventReceivePort::new(outlet));
        rt.hypervisor.apply_change_unchecked(port.into());
    }
    let calls = vec![
        [ENABLE_LOGICAL_SPE, SPE, SPU, 0, 0, 0, 0, 0, 0],
        [DESTRUCT_LOGICAL_SPE, SPE, 0, 0, 0, 0, 0, 0, 0],
    ];
    rt.register_unit_with(|id| Caller { id, calls });

    for held in [true, false] {
        let before = rt.spu_areas.sync_term(&rt.registry);
        let mut step = rt.step().unwrap();
        rt.commit_step(&mut step).unwrap();
        assert_eq!(rt.hypervisor.refusal(), None);
        let spes = rt.hypervisor.groups().spe().enabled().enabled();
        assert_eq!(spes.contains_key(&SPE), held);

        let after = rt.spu_areas.sync_term(&rt.registry);
        assert_ne!(after, before, "held: {held}");
        // Each commit with an access to an area does this first.
        rt.record_spus_taken_back();
        assert_eq!(rt.spu_areas.sync_term(&rt.registry), after, "held: {held}");
    }
}

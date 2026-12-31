//! The interrupt status of each kind of stop, the rule for the interrupts
//! that an SPU sends, and the deadline of an SPU whose decrementer halts.

use cellgov_effects::{Effect, WritePayload};
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, FakeIsaUnit, UnitStatus};
use cellgov_lv1::{InterruptMask, SpeChange};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{SPU_STATUS_R, SPU_STATUS_W};
use cellgov_ps3_abi::hw::spu_area::{MFC_CNTL_DH, MFC_CNTL_OFFSET};
use cellgov_ps3_abi::hw::spu_privilege_1::INT_STAT_OFFSETS;
use cellgov_ps3_abi::lv1::spe::LOGICAL_SPE_PRIV2_OFFSET;
use cellgov_time::{Budget, GuestTicks};

use super::super::spu_privilege_1::tests::{runtime, runtime_with_spe, AT, SPU};
use super::*;
use crate::runtime::StepError;
use crate::timer_queue::TimerWakeKind;

const SPE: u64 = 40;
const SOURCE: UnitId = UnitId::new(0);

/// A parked unit whose decrementer ends its wait at a tick.
#[derive(Clone)]
struct WaitsForTm {
    unit: FakeIsaUnit,
    deadline: GuestTicks,
    /// A halted decrementer ends no wait, so it gives no deadline.
    halted: bool,
}

impl ExecutionUnit for WaitsForTm {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.unit.unit_id()
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Blocked
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.unit.run_until_yield(budget, ctx, effects)
    }

    fn snapshot(&self) {}

    fn event_deadline(&self) -> Option<GuestTicks> {
        (!self.halted).then_some(self.deadline)
    }

    fn halt_decrementer(&mut self, halted: bool, _now: GuestTicks) {
        self.halted = halted;
    }
}

#[test]
fn a_halt_of_the_decrementer_cancels_only_a_deadline_that_is_still_to_come() {
    // The store to MFC_CNTL at tick 5, the deadline, and the wakes that
    // stay queued.
    let rows = [
        (MFC_CNTL_DH, 6, 0),
        // The count passed 0 before the halt, so Tm still ends the wait.
        (MFC_CNTL_DH, 5, 1),
        (0, 6, 1),
    ];
    for (value, deadline, queued) in rows {
        let mut rt = runtime();
        rt.time = GuestTicks::new(5);
        let deadline = GuestTicks::new(deadline);
        let unit = rt.register_unit_with(|id| WaitsForTm {
            unit: FakeIsaUnit::new(id, vec![]),
            deadline,
            halted: false,
        });
        rt.spu_areas.0.get_mut(&SPU).unwrap().unit = unit;
        rt.timer_wakes
            .insert(deadline, unit, TimerWakeKind::UnitEvent);
        let register = AT.area + LOGICAL_SPE_PRIV2_OFFSET + MFC_CNTL_OFFSET;
        let store = Effect::shared_write(
            ByteRange::new(GuestAddr::new(register), 8).unwrap(),
            WritePayload::from_slice(&value.to_be_bytes()),
            SOURCE,
            GuestTicks::ZERO,
        );
        rt.route_spu_area_stores(AddressSpaceId::BOOT, &[store]);
        let refused = "runtime.spu_area_store_refused";
        assert_eq!(rt.lv2_host.invariant_break_site_count(refused), 0);
        assert_eq!(rt.timer_wakes.len(), queued, "{value:#x} {deadline:?}");
        let after = rt.registry.get(unit).unwrap().event_deadline();
        assert_eq!(after.is_none(), value == MFC_CNTL_DH, "{value:#x}");
    }
}

#[test]
fn each_cause_of_a_stop_sets_the_status_bit_of_its_class() {
    // Class 0 SE is bit 61 [CBEA p:274 s:21.7.1]. Class 2 H is bit 61, and
    // S is bit 62 [CBEA p:276 s:21.7.3].
    let rows = [
        (SPU_STATUS_P, 0, 0x2),
        (0x2A << 16 | SPU_STATUS_P, 0, 0x2),
        (SPU_STATUS_H, 0, 0x4),
        (SPU_STATUS_I, 0x4, 0),
        (SPU_STATUS_C, 0x4, 0),
        // A stop request sets no bit, also while the SPU waits.
        (0, 0, 0),
        (SPU_STATUS_W, 0, 0),
        (SPU_STATUS_R, 0, 0),
    ];
    for (status, class_0, class_2) in rows {
        let bits = stop_interrupts(status);
        assert_eq!(bits, [(0, class_0), (2, class_2)], "{status:#x}");
    }
}

#[test]
fn an_spu_sends_one_interrupt_of_a_masked_status_until_a_store_to_the_status_register() {
    let mut rt = runtime_with_spe(SPE);
    // An empty mailbox holds the threshold bit of class 2 at 1.
    rt.spu_areas.0.get_mut(&SPU).unwrap().interrupts.0 = [0x4, 0, 0x12];
    let due = |rt: &Runtime| -> Vec<(usize, u64)> {
        let due = rt.due_spu_interrupts(SOURCE);
        assert!(due.iter().all(|due| (due.spu, due.unit) == (SPU, SOURCE)));
        due.iter().map(|due| (due.class, due.status)).collect()
    };
    let mask = |rt: &mut Runtime, spe, class, mask| {
        let mask = InterruptMask { spe, class, mask };
        rt.hypervisor
            .apply_change_unchecked(SpeChange::InterruptMaskSet(mask).into());
    };
    assert_eq!(due(&rt), []);
    // The mask of an SPE that holds no SPU.
    mask(&mut rt, SPE + 1, 2, 0x2);
    // A mask with no bit of the status.
    mask(&mut rt, SPE, 2, 0x5);
    assert_eq!(due(&rt), []);
    // The packet holds the whole status register.
    mask(&mut rt, SPE, 2, 0x7);
    assert_eq!(due(&rt), [(2, 0x12)]);
    mask(&mut rt, SPE, 0, 0x7);
    assert_eq!(due(&rt), [(0, 0x4), (2, 0x12)]);

    rt.spu_areas.0.get_mut(&SPU).unwrap().packets = [true; 3];
    assert_eq!(due(&rt), []);
    // A store that clears no bit also ends the wait, for its own class.
    let register = AT.privilege_1 + INT_STAT_OFFSETS[2];
    let store = Effect::shared_write(
        ByteRange::new(GuestAddr::new(register), 8).unwrap(),
        WritePayload::from_slice(&[0; 8]),
        SOURCE,
        GuestTicks::ZERO,
    );
    rt.route_spu_privilege_1_stores(AddressSpaceId::BOOT, &[store]);
    assert_eq!(due(&rt), [(2, 0x12)]);

    // lv1 took the SPU back.
    rt.hypervisor
        .apply_change_unchecked(SpeChange::Destructed(SPE).into());
    assert_eq!(due(&rt), []);
}

#[test]
fn an_interrupt_that_a_hypercall_makes_due_counts_as_sent_and_each_other_commit_sends() {
    let mut rt = runtime_with_spe(SPE);
    let spu = rt.spu_areas.0[&SPU].unit;
    let ppu = rt.register_unit_with(|id| FakeIsaUnit::new(id, vec![]));
    rt.spu_areas.0.get_mut(&SPU).unwrap().interrupts.0[2] = 0x2;
    let mask = InterruptMask {
        spe: SPE,
        class: 2,
        mask: 0x7,
    };
    rt.hypervisor
        .apply_change_unchecked(SpeChange::InterruptMaskSet(mask).into());
    // The runtime names no firmware, so no source gives the outlet, and a
    // send is a refusal. The commit of the hypercall sends nothing, and the
    // later step of the SPU sends no second interrupt.
    for (source, hypercall) in [(ppu, true), (spu, false)] {
        rt.follow_spu_areas(source, hypercall);
        assert_eq!(rt.landed_refusal(), None, "{source:?}");
        assert_eq!(rt.spu_areas.0[&SPU].packets, [false, false, true]);
    }

    // The status is due again at a commit of the PPU that is no hypercall.
    // The refusal stops the run, and the interrupt stays due.
    rt.spu_areas.0.get_mut(&SPU).unwrap().packets = [false; 3];
    rt.follow_spu_areas(ppu, false);
    assert_eq!(rt.landed_refusal(), Some(StepError::HypercallRefused));
    assert_eq!(rt.spu_areas.0[&SPU].packets, [false; 3]);

    // A commit after the refusal marks nothing.
    rt.follow_spu_areas(ppu, true);
    assert_eq!(rt.spu_areas.0[&SPU].packets, [false; 3]);
}

#[test]
fn an_spu_with_no_area_does_not_start() {
    let mut rt = Runtime::new(GuestMemory::new(16), cellgov_time::Budget::new(1), 1);
    assert_eq!(rt.start_spu(SPU), Err(ProblemStateError::UnknownUnit));
}

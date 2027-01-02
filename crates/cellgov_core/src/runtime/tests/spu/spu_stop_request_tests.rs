//! A stop request shows the step that the SPU already took, so nothing of the
//! SPU changes after its stop.

use super::*;

/// The tick at which the step of [`RunsOn`] ends.
const STEP_END: u64 = 20;

/// The store of a stop request.
const STOP: (u32, u32) = (SPU_RUN_CNTL_OFFSET, 0);

/// An SPU whose step stores [`STORED`], writes its interrupt mailbox and does
/// not stop.
#[derive(Clone)]
struct RunsOn {
    id: UnitId,
    stepped: bool,
    requested: bool,
    writes: Vec<(u32, u32)>,
}

impl ExecutionUnit for RunsOn {
    type Snapshot = ();
    fn unit_id(&self) -> UnitId {
        self.id
    }
    fn status(&self) -> UnitStatus {
        if self.requested {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }
    fn stop_registers(&self) -> Option<StopRegisters> {
        let stop = StopRegisters { status: 0, npc: 0 };
        self.requested.then_some(stop)
    }
    fn spu_status(&self) -> Option<u32> {
        Some(if self.requested { 0 } else { SPU_STATUS_R })
    }
    fn request_stop(&mut self, _waiting: bool) -> Result<(), ProblemStateError> {
        self.requested = true;
        Ok(())
    }
    fn restart(&mut self) -> Result<(), RestartError> {
        if std::mem::take(&mut self.requested) {
            Ok(())
        } else {
            Err(RestartError::NotStopped)
        }
    }
    fn out_mailboxes(&self) -> Option<OutMailboxes> {
        Some(OutMailboxes {
            out_mbox: None,
            out_intr_mbox: self.stepped.then_some(7),
        })
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.stepped = true;
        self.writes = vec![(STORED_AT, 16)];
        ExecutionStepResult::yielded(YieldReason::BudgetExhausted, InstructionCost::new(STEP_END))
    }
    fn read_local_store(&self, lsa: u32, len: u32) -> Result<Vec<u8>, ProblemStateError> {
        assert_eq!((lsa, len), (STORED_AT, 16));
        Ok(STORED.to_vec())
    }
    fn drain_local_store_writes(&mut self) -> Vec<(u32, u32)> {
        std::mem::take(&mut self.writes)
    }
    fn snapshot(&self) {}
}

/// What the area shows: `SPU_Status`, `SPU_Mbox_Stat` and the first byte that
/// the step stored.
fn shown(rt: &Runtime) -> (u32, u32, u8) {
    let at = GuestAddr::new(AT.area + u64::from(STORED_AT));
    let window = rt.memory.read(ByteRange::new(at, 1).expect("a byte"));
    (
        problem_word(rt, SPU_STATUS_OFFSET),
        problem_word(rt, SPU_MBOX_STAT_OFFSET),
        window.expect("the window")[0],
    )
}

#[test]
fn a_stop_request_shows_the_kept_step_and_nothing_of_the_spu_changes_after_it() {
    // The step ends at 20. Each row gives the tick of the thread's stores to
    // SPU_RunCntl, the stores and the SPU_Status after them. It also gives the
    // tick at which lv1 gets the interrupt of the message. A third clock is
    // before each of these ticks.
    // [CBEA p:92 s:8.5.1] After a stop request, the SPU issues no instruction.
    // [CBEA p:94 s:8.5.2] The status of a stopped SPU stays the same until software changes it.
    // [CBEA p:100 s:8.6.3] SPU_Mbox_Stat counts the interrupt messages and the free inbound entries.
    for (stored, requests, status, sent_at) in [
        (15, vec![STOP], 0, 15),
        (15, vec![STOP, RUN], SPU_STATUS_R, 15),
        (30, vec![STOP], 0, STEP_END),
    ] {
        let row = format!("{} requests at {stored}", requests.len());
        let mut rt = runtime_with_masked_stop();
        let spu = rt.register_unit_with(|id| RunsOn {
            id,
            stepped: false,
            requested: false,
            writes: vec![],
        });
        let inbound = MailboxId::new(spu.raw());
        assert!(rt.mailbox_registry.register_at(inbound, 4));
        let area = rt.spu_areas.0.get_mut(&SPU).expect("the area");
        area.unit = spu;
        area.started = true;
        let (kernel, _) = spawn(&mut rt, 0, vec![Step::Idle(stored)], None, KERNEL_MSR, 0);
        let script = vec![Step::Idle(1), Step::Idle(50)];
        let (behind, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        rt.project_spu_area(SPU);
        assert_eq!(step(&mut rt), spu, "{row}");
        assert_eq!(shown(&rt), (SPU_STATUS_R, 0x0000_0400, 0), "{row}");

        let mut stores = rt.step().expect("a step");
        assert_eq!(stores.unit, kernel, "{row}");
        let words = requests.iter();
        let words = words.map(|&(at, word)| problem_store(kernel, at, word));
        stores.effects.extend(words);
        rt.commit_step(&mut stores).expect("commit");
        let stopped = (status, 0x0001_0400, STORED[0]);
        assert_eq!(shown(&rt), stopped, "{row}");
        assert!(!pending(&rt), "{row}");
        let tick = GuestTicks::new(sent_at);
        assert_eq!(rt.held_inputs.next_tick(), Some(tick), "{row}");

        assert_eq!(step(&mut rt), behind, "{row}");
        assert_eq!(step(&mut rt), behind, "{row}");
        assert_eq!(shown(&rt), stopped, "{row}");
        assert!(pending(&rt), "{row}");
        assert!(rt.held_inputs.is_empty(), "{row}");
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
    }
}

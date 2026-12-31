//! An SPU interrupt comes after the events before its tick, and waits until no
//! runnable clock is before it.

use cellgov_exec::{OutMailboxes, ProblemStateError, RestartError, StopRegisters};
use cellgov_lv1::{
    EnabledSpe, EventReceivePort, InterruptChange, InterruptMask, IrqStateBitmapKey,
    IrqStateBitmapRegistration, LogicalSpe, SpeChange, SpeInterruptClass, StateChange,
};
use cellgov_ps3_abi::hw::spu::{
    SPU_IN_MBOX_OFFSET, SPU_LSLR_FULL, SPU_MBOX_STAT_OFFSET, SPU_NPC_OFFSET, SPU_OUT_MBOX_OFFSET,
    SPU_RUN_CNTL_OFFSET, SPU_RUN_CNTL_RUN_REQUEST, SPU_STATUS_OFFSET, SPU_STATUS_P, SPU_STATUS_R,
};
use cellgov_ps3_abi::hw::spu_area::SPU_LSLR_OFFSET;
use cellgov_ps3_abi::hw::spu_privilege_1::{INT_STAT_OFFSETS, MFC_DAR_OFFSET};
use cellgov_ps3_abi::lv1::call::{DESTRUCT_LOGICAL_SPE, GET_LOGICAL_PPE_ID};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::spe::{
    game_os_spe_by_id, LOGICAL_SPE_PRIV2_OFFSET, LOGICAL_SPE_PROBLEM_OFFSET,
};
use cellgov_ps3_abi::lv2::spu::raw_spu::{INT_STAT_MAILBOX, INT_STAT_MAILBOX_THRESHOLD};
use cellgov_sync::MailboxId;
use cellgov_time::GuestTicks;

use super::super::super::spu_privilege_1::tests::{
    construct_space, enabled, load, open_stopped_spu, AT, SPU,
};
use super::*;
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::spu_area::SpuAreaRefusal;

#[path = "spu_kept_view_tests.rs"]
mod kept_view;
#[path = "spu_stop_request_tests.rs"]
mod stop_request;

/// The spe id of a type 0 SPE of the 4.93 kernel.
const SPE: u64 = 40;

/// The class of a stop-and-signal, and its status bit
/// [CBEA p:276 s:21.7.3].
const CLASS: usize = 2;
const STOPPED: u64 = 0x2;

/// The number of the thread that stays behind. It has no plug.
const BEHIND: u8 = 2;

/// An SPU whose one step costs the given number of ticks and stops it.
#[derive(Clone)]
struct StopsAfter {
    id: UnitId,
    ticks: u64,
    /// What the step writes to each outbound mailbox.
    message: Option<u32>,
    /// A read took the message of `SPU_Out_Mbox`.
    message_read: bool,
    npc: u32,
    stopped: bool,
    /// The quadword of the local store at [`STORED_AT`]. The step stores
    /// [`STORED`].
    local_store: [u8; 16],
    /// The word of `SPU_LSLR`.
    limit: u32,
    /// The store and the MFC address of the step that nothing took yet.
    writes: Vec<(u32, u32)>,
    mfc_address: Option<u64>,
}

/// What the step of [`StopsAfter`] stores, and the effective address of its
/// MFC command.
const STORED: [u8; 16] = [0x5A; 16];
const STORED_AT: u32 = 0x2_0000;
const MFC_EA: u64 = 0x1_2340;

impl ExecutionUnit for StopsAfter {
    type Snapshot = ();
    fn unit_id(&self) -> UnitId {
        self.id
    }
    fn status(&self) -> UnitStatus {
        if self.stopped {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }
    fn stop_registers(&self) -> Option<StopRegisters> {
        self.stopped.then_some(StopRegisters {
            status: SPU_STATUS_P,
            npc: self.npc,
        })
    }
    fn write_npc(&mut self, npc: u32) -> Result<(), ProblemStateError> {
        self.npc = npc;
        Ok(())
    }
    fn out_mailboxes(&self) -> Option<OutMailboxes> {
        Some(OutMailboxes {
            out_mbox: self.message.filter(|_| self.stopped && !self.message_read),
            out_intr_mbox: self.message.filter(|_| self.stopped),
        })
    }
    fn read_out_mbox(&mut self) -> Result<Option<u32>, ProblemStateError> {
        let held = self.out_mailboxes().and_then(|held| held.out_mbox);
        self.message_read = true;
        Ok(held)
    }
    fn spu_status(&self) -> Option<u32> {
        Some(if self.stopped {
            SPU_STATUS_P
        } else {
            SPU_STATUS_R
        })
    }
    fn restart(&mut self) -> Result<(), RestartError> {
        self.stopped = false;
        Ok(())
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.stopped = true;
        self.local_store = STORED;
        self.writes = vec![(STORED_AT, 16)];
        self.mfc_address = Some(MFC_EA);
        ExecutionStepResult::yielded(
            YieldReason::BudgetExhausted,
            InstructionCost::new(self.ticks),
        )
    }
    fn read_local_store(&self, lsa: u32, len: u32) -> Result<Vec<u8>, ProblemStateError> {
        assert_eq!((lsa, len), (STORED_AT, 16));
        // An address past the limit wraps to a quadword that nothing wrote.
        let wraps = lsa & self.limit != lsa;
        Ok(if wraps { [0; 16] } else { self.local_store }.to_vec())
    }
    fn local_storage_limit(&self) -> Option<u32> {
        Some(self.limit)
    }
    fn set_local_storage_limit(&mut self, limit: u32) -> Result<(), ProblemStateError> {
        self.limit = limit;
        Ok(())
    }
    fn land_local_store(&mut self, lsa: u32, bytes: &[u8]) -> Result<(), ProblemStateError> {
        assert_eq!(lsa, STORED_AT);
        self.local_store.copy_from_slice(bytes);
        Ok(())
    }
    fn drain_local_store_writes(&mut self) -> Vec<(u32, u32)> {
        std::mem::take(&mut self.writes)
    }
    fn take_mfc_address(&mut self) -> Option<u64> {
        self.mfc_address.take()
    }
    fn snapshot(&self) {}
}

pub(super) fn outlet() -> u64 {
    let spe = game_os_spe_by_id("4.93", SPE).expect("a type 0 SPE of the 4.93 kernel");
    spe.outlets[CLASS]
}

/// A runtime whose lv1 holds [`SPE`] on [`SPU`], with the stop bit and the
/// mailbox bit in the mask of their class. The outlet of the class is on
/// [`PLUG`] of thread 1.
pub(super) fn runtime_with_masked_stop() -> Runtime {
    let mut rt = runtime(PLUG_BIT);
    open_stopped_spu(&mut rt);
    let key = IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 1,
    };
    let spe = LogicalSpe {
        id: SPE,
        spe_type: 0,
        vas_id: 2,
        area: 0x0000_4C00_0028_0000,
        shadow: 0x0000_3000_0000_6000,
        shadow_real: 0x20_0000,
    };
    let on_spu = EnabledSpe { spe: SPE, spu: SPU };
    let mask = InterruptMask {
        spe: SPE,
        class: CLASS as u64,
        mask: STOPPED | INT_STAT_MAILBOX,
    };
    let changes: [StateChange; 6] = [
        InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
            key,
            lpar_address: BITMAP,
        })
        .into(),
        InterruptChange::OutletConstructed(EventReceivePort::new(outlet())).into(),
        InterruptChange::OutletPlugConnect(EventReceivePort {
            id: outlet(),
            connection: Some(key),
            plug: PLUG as u8,
        })
        .into(),
        SpeChange::Constructed(spe).into(),
        SpeChange::Enabled(on_spu).into(),
        SpeChange::InterruptMaskSet(mask).into(),
    ];
    for change in changes {
        rt.hypervisor.apply_change_unchecked(change);
    }
    let spe = game_os_spe_by_id("4.93", SPE).expect("a type 0 SPE of the 4.93 kernel");
    for other in spe.outlets.into_iter().filter(|&id| id != outlet()) {
        let port = InterruptChange::OutletConstructed(EventReceivePort::new(other));
        rt.hypervisor.apply_change_unchecked(port.into());
    }
    construct_space(&mut rt);
    rt.route_spu_area_stores(AddressSpaceId::BOOT, &[]);
    rt
}

/// Puts an SPU whose step ends `ticks` after the present time behind the area.
pub(super) fn start_spu(rt: &mut Runtime, ticks: u64) -> UnitId {
    start_spu_that_writes(rt, ticks, None)
}

/// [`start_spu`] for an SPU whose step writes `message` to each outbound
/// mailbox.
fn start_spu_that_writes(rt: &mut Runtime, ticks: u64, message: Option<u32>) -> UnitId {
    let unit = rt.register_unit_with(|id| StopsAfter {
        id,
        ticks,
        message,
        message_read: false,
        npc: 0,
        stopped: false,
        local_store: [0; 16],
        limit: SPU_LSLR_FULL,
        writes: vec![],
        mfc_address: None,
    });
    rt.spu_areas.0.get_mut(&SPU).expect("the area").unit = unit;
    unit
}

fn pending(rt: &Runtime) -> bool {
    let ports = rt.hypervisor().groups().interrupt().ports();
    ports.is_pending(outlet())
}

/// The classes whose interrupt lv1 holds as sent.
fn sent(rt: &Runtime) -> Vec<u64> {
    let sent = rt.hypervisor().groups().spe().sent();
    let holds = |&class: &u64| sent.holds(SpeInterruptClass { spe: SPE, class });
    (0..3).filter(holds).collect()
}

#[test]
fn a_thread_takes_the_interrupt_of_an_spu_step_at_its_first_boundary_from_the_end_of_the_step_on() {
    // The step ends at 21 and makes the interrupt of the mask bit due. Each row
    // gives the tick at which the decrementer of thread 1 ends its `pause`, and
    // whether a third unit is behind that tick. It then gives the first boundary
    // of the thread at or after 21, and the raiser of the exception. lv1 ends the pause at the
    // deadline and gives no external interrupt there. At one tick, lv1 drains
    // the external interrupts first, so the interrupt ends the pause.
    // Facts: `lv1.dispatch.decrementer_wake.3`,
    // `lv1.dispatch.interrupt_order.external_first`,
    // `lv1.interrupt.pause_step.3`.
    let rows = [
        (None, false, 21, ExternalRaiser::Handler),
        (Some(11), false, 23, ExternalRaiser::Handler),
        (Some(11), true, 23, ExternalRaiser::Handler),
        (Some(20), false, 24, ExternalRaiser::Handler),
        (Some(21), false, 21, ExternalRaiser::Return),
    ];
    let causes = [(STOPPED, None), (INT_STAT_MAILBOX, Some(7))];
    let rows = causes
        .into_iter()
        .flat_map(|cause| rows.map(|row| (cause, row)));
    for ((bit, message), (deadline, third, boundary, raiser)) in rows {
        let row = format!("mask {bit:#x}, deadline {deadline:?}, third {third}");
        let mut rt = runtime_with_masked_stop();
        let mask = SpeChange::InterruptMaskSet(InterruptMask {
            spe: SPE,
            class: CLASS as u64,
            mask: bit,
        });
        rt.hypervisor.apply_change_unchecked(mask.into());
        let first = if deadline.is_some() {
            call(SEND_SC, PAUSE, &[0])
        } else {
            Step::Idle(1)
        };
        let mut script = vec![first];
        script.extend([Step::Idle(4); 8]);
        let (unit, thread_1) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        thread_1.borrow_mut().decrementer_deadlines = deadline.into_iter().collect();
        assert_eq!(step(&mut rt), unit, "{row}");
        if third {
            let behind = vec![Step::Idle(5), Step::Idle(50)];
            register(&mut rt, BEHIND, behind, None);
        }
        start_spu_that_writes(&mut rt, 20, message);

        let mut taken = None;
        for _ in 0..STEP_CAP {
            let start = rt.registry.clock(unit).raw();
            step(&mut rt);
            if thread_1.borrow().interrupts == 1 {
                taken = Some(start);
                break;
            }
        }

        assert_eq!(taken, Some(boundary), "{row}");
        let thread_1 = thread_1.borrow();
        let ended: Vec<_> = deadline.map(|tick| (0, tick)).into_iter().collect();
        assert_eq!(thread_1.decrementer_writes, ended, "{row}");
        assert_eq!(thread_1.raisers, [raiser], "{row}");
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
    }
}

/// A run in which an SPU stopped at 20 or 21, and the runtime keeps its
/// interrupt because thread 1 is behind.
struct Kept {
    rt: Runtime,
    behind: UnitId,
    thread_1: Shared,
    spu: UnitId,
}

/// Runs to a [`Kept`] whose thread 1 then makes the hypercall `inputs` at 15.
///
/// If `shown`, a `pause` holds the thread until 11. The thread falls behind
/// only when that wake fires ahead of the interrupt, and the area shows the
/// step of the SPU by then. If not, the runtime keeps the whole step.
fn kept_before_call(shown: bool, inputs: [u64; 9]) -> Kept {
    let mut rt = runtime_with_masked_stop();
    let (first, cost) = if shown {
        (call(SEND_SC, PAUSE, &[0]), 4)
    } else {
        (Step::Idle(1), 14)
    };
    let script = vec![
        first,
        Step::CallCosting(cost, SEND_SC, inputs),
        Step::Idle(50),
        Step::Idle(50),
    ];
    let (behind, thread_1) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
    thread_1.borrow_mut().decrementer_deadlines = vec![11];
    // At one clock the unit with the lower id runs first, so an SPU that must
    // run before the call starts before the thread's first step.
    let early = (!shown).then(|| start_spu(&mut rt, 20));
    assert_eq!(step(&mut rt), behind, "shown {shown}");
    let spu = early.unwrap_or_else(|| start_spu(&mut rt, 20));
    assert_eq!(step(&mut rt), spu, "shown {shown}");
    assert!(!pending(&rt), "shown {shown}");
    assert!(!rt.held_inputs.is_empty(), "shown {shown}");
    Kept {
        rt,
        behind,
        thread_1,
        spu,
    }
}

#[test]
fn a_destruct_before_the_end_of_a_kept_spu_step_drops_the_step_and_its_interrupt() {
    // Each row: whether the area shows the step before the destruct, and whether
    // lv1 enables the next SPE on the SPU before the end of the step.
    for (shown, next) in [(false, false), (true, false), (false, true), (true, true)] {
        let row = format!("shown {shown}, next SPE {next}");
        let destruct = [DESTRUCT_LOGICAL_SPE, SPE, 0, 0, 0, 0, 0, 0, 0];
        let kept = kept_before_call(shown, destruct);
        let (mut rt, behind) = (kept.rt, kept.behind);
        let inbound = MailboxId::new(kept.spu.raw());
        assert!(rt.mailbox_registry.register_at(inbound, 4), "{row}");
        assert_eq!(step(&mut rt), behind, "{row}");
        let spes = rt.hypervisor().groups().spe().enabled().enabled();
        assert!(spes.is_empty(), "{row}");
        let dropped = rt.held_inputs.is_empty();
        if next {
            for change in enabled(SPE + 1) {
                rt.hypervisor.apply_change_unchecked(change.into());
            }
            rt.route_spu_area_stores(AddressSpaceId::BOOT, &[]);
        }

        assert_eq!(step(&mut rt), behind, "{row}");
        assert!(rt.registry.clock(behind).raw() > 21, "{row}");
        // The take-back clears the stop bit that the area showed. The empty
        // mailbox sets its bit again.
        // Facts: `hw.spu.area_reset.take_back_interrupt_status`,
        // `hw.spu.privilege_1.idle_class_2`.
        let status = load(&rt, INT_STAT_OFFSETS[CLASS]);
        assert_eq!(status, Some(INT_STAT_MAILBOX_THRESHOLD), "{row}");
        let (bytes, address) = if shown {
            (STORED, Some(MFC_EA))
        } else {
            ([0; 16], None)
        };
        assert_eq!(load(&rt, MFC_DAR_OFFSET), address, "{row}");
        assert!(dropped, "{row}");
        let window =
            ByteRange::new(GuestAddr::new(AT.area + u64::from(STORED_AT)), 16).expect("a range");
        let window = rt.memory.read(window);
        assert_eq!(window.as_deref(), Some(&bytes[..]), "{row}");
        let spu = rt.registry.get(kept.spu).expect("the SPU");
        assert_eq!(
            spu.read_local_store(STORED_AT, 16).as_deref(),
            Ok(&bytes[..]),
            "{row}"
        );
        assert_eq!(kept.thread_1.borrow().raisers, [], "{row}");
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
    }
}

/// The word at the problem state register `offset` of the area.
fn problem_word(rt: &Runtime, offset: u32) -> u32 {
    let at = AT.area + LOGICAL_SPE_PROBLEM_OFFSET + u64::from(offset);
    let window = ByteRange::new(GuestAddr::new(at), 4).expect("a word");
    let bytes = rt.memory.read(window).expect("the window");
    u32::from_be_bytes(bytes[..].try_into().expect("a word"))
}

/// Stores to problem state registers: the next address, a run request, and a
/// message to the inbound mailbox.
const NEXT_ADDRESS: (u32, u32) = (SPU_NPC_OFFSET, 0x100);
const RUN: (u32, u32) = (SPU_RUN_CNTL_OFFSET, SPU_RUN_CNTL_RUN_REQUEST);
const SEND: (u32, u32) = (SPU_IN_MBOX_OFFSET, 6);

fn problem_store(source: UnitId, offset: u32, word: u32) -> Effect {
    let at = AT.area + LOGICAL_SPE_PROBLEM_OFFSET + u64::from(offset);
    Effect::shared_write(
        ByteRange::new(GuestAddr::new(at), 4).expect("a word"),
        WritePayload::from_slice(&word.to_be_bytes()),
        source,
        GuestTicks::ZERO,
    )
}

#[test]
fn a_store_acts_on_a_kept_spu_step_only_from_the_end_of_the_step_on() {
    // The step of the SPU ends at 20. It reads the one inbound message and
    // stops. A third clock stays before 20, while a thread stores the next
    // address, a run request and a message. Each row gives the tick of the
    // stores, and whether they find a stopped SPU with an empty mailbox. The
    // stop sets its status bit in each row. The empty mailbox sets its bit only
    // in a row whose stores find that SPU.
    // [SPU-ISA p:31 s:3] The limit of the local store must not change while the SPU runs.
    // [CBEA p:95 s:8.5.3] A store to SPU_NPC while the SPU runs has no effect.
    // [CBEA p:268 s:21.5.3] The mailbox bit comes when the amount of data falls below the threshold.
    for (stored, restarts) in [(15, false), (20, true), (30, true)] {
        let mut rt = runtime_with_masked_stop();
        let spu = start_spu(&mut rt, 20);
        let inbound = MailboxId::new(spu.raw());
        assert!(rt.mailbox_registry.register_at(inbound, 4));
        let mut mailbox = rt.mailbox_registry.get_mut(inbound).expect("the mailbox");
        assert!(mailbox.try_send(5));
        drop(mailbox);
        let area = rt.spu_areas.0.get_mut(&SPU).expect("the area");
        area.started = true;
        area.interrupts.0[CLASS] = 0;
        let (kernel, _) = spawn(&mut rt, 0, vec![Step::Idle(stored)], None, KERNEL_MSR, 0);
        let script = vec![Step::Idle(1), Step::Idle(50)];
        let (behind, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        rt.project_spu_area(SPU);
        let mut spu_step = rt.step().expect("a step");
        assert_eq!(spu_step.unit, spu, "{stored}");
        let mut mailbox = rt.mailbox_registry.get_mut(inbound).expect("the mailbox");
        assert_eq!(mailbox.try_receive(), Some(5), "{stored}");
        drop(mailbox);
        rt.commit_step(&mut spu_step).expect("commit");

        let mut stores = rt.step().expect("a step");
        assert_eq!(stores.unit, kernel, "{stored}");
        let limit = AT.area + LOGICAL_SPE_PRIV2_OFFSET + SPU_LSLR_OFFSET;
        stores.effects.push(Effect::shared_write(
            ByteRange::new(GuestAddr::new(limit), 8).expect("a doubleword"),
            WritePayload::from_slice(&u64::from(SPU_LSLR_FULL).to_be_bytes()),
            kernel,
            GuestTicks::ZERO,
        ));
        let refused = rt.refused_spu_area_access(&stores);
        let refusal = (!restarts).then_some(SpuAreaRefusal::StorageLimitInUse);
        assert_eq!(refused.map(|access| access.refusal), refusal, "{stored}");
        stores.effects.clear();
        let words = [NEXT_ADDRESS, RUN, SEND];
        let words = words.map(|(offset, word)| problem_store(kernel, offset, word));
        stores.effects.extend(words);
        rt.commit_step(&mut stores).expect("commit");
        assert!(!rt.held_inputs.is_empty(), "{stored}");
        let (status, clock) = if restarts {
            (UnitStatus::Runnable, stored)
        } else {
            (UnitStatus::Finished, 20)
        };
        assert_eq!(rt.registry.effective_status(spu), Some(status), "{stored}");
        assert_eq!(rt.registry.clock(spu).raw(), clock, "{stored}");
        assert_eq!(problem_word(&rt, SPU_STATUS_OFFSET), SPU_STATUS_R);
        assert_eq!(rt.spu_areas.0[&SPU].interrupts.0[CLASS], 0, "{stored}");
        assert!(!pending(&rt), "{stored}");

        assert_eq!(step(&mut rt), behind, "{stored}");
        for _ in 0..2 {
            if !rt.held_inputs.is_empty() {
                assert_ne!(step(&mut rt), spu, "{stored}");
            }
        }
        assert!(rt.held_inputs.is_empty(), "{stored}");
        assert!(pending(&rt), "{stored}");
        let emptied = if restarts {
            INT_STAT_MAILBOX_THRESHOLD
        } else {
            0
        };
        let bits = rt.spu_areas.0[&SPU].interrupts.0[CLASS];
        assert_eq!(bits, STOPPED | emptied, "{stored}");
        let shown = if restarts { SPU_STATUS_R } else { SPU_STATUS_P };
        assert_eq!(problem_word(&rt, SPU_STATUS_OFFSET), shown, "{stored}");
        assert_eq!(rt.hypervisor().refusal(), None, "{stored}");
    }
}

#[test]
fn the_area_hides_a_kept_spu_step_from_the_commits_and_the_stores_before_its_end() {
    // The commit at 15 of the thread that is behind is a hypercall or not. The
    // step of the SPU reads its one inbound message, writes both outbound
    // mailboxes and stops. SPU_Mbox_Stat counts the interrupt messages, the
    // free inbound entries and the outbound messages [CBEA p:100 s:8.6.3].
    let plain = [GET_LOGICAL_PPE_ID, 0, 0, 0, 0, 0, 0, 0, 0];
    for second in [Step::CallCosting(14, SEND_SC, plain), Step::Idle(14)] {
        let row = format!("calls {}", matches!(second, Step::CallCosting(..)));
        let mut rt = runtime_with_masked_stop();
        let script = vec![Step::Idle(1), second, Step::Idle(50), Step::Idle(50)];
        let (behind, thread_1) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        let spu = start_spu_that_writes(&mut rt, 20, Some(7));
        let inbound = MailboxId::new(spu.raw());
        assert!(rt.mailbox_registry.register_at(inbound, 4));
        let mut mailbox = rt.mailbox_registry.get_mut(inbound).expect("the mailbox");
        assert!(mailbox.try_send(5));
        drop(mailbox);
        let area = rt.spu_areas.0.get_mut(&SPU).expect("the area");
        area.started = true;
        area.interrupts.0[CLASS] = 0;
        // The windows hold the counts from before the step.
        rt.project_spu_area(SPU);
        // The address that the stop of the step leaves in SPU_NPC.
        rt.write_unit_npc(spu, 0x40).expect("the next address");
        assert_eq!(step(&mut rt), behind, "{row}");
        let mut spu_step = rt.step().expect("a step");
        assert_eq!(spu_step.unit, spu, "{row}");
        let mut mailbox = rt.mailbox_registry.get_mut(inbound).expect("the mailbox");
        assert_eq!(mailbox.try_receive(), Some(5), "{row}");
        drop(mailbox);
        rt.commit_step(&mut spu_step).expect("commit");

        // The kernel stores the next address and a run request to an SPU that
        // still runs for it.
        rt.time = GuestTicks::new(15);
        let stores = [NEXT_ADDRESS, RUN].map(|(offset, word)| problem_store(behind, offset, word));
        rt.route_spu_area_stores(AddressSpaceId::BOOT, &stores);
        // The thread loads the whole word of SPU_Status. The console gave 0 for
        // the stop code of an SPU that runs.
        // Facts: `hw.spu.stop.code_while_running`.
        let mut load = rt.step().expect("a step");
        assert_eq!(load.unit, behind, "{row}");
        let status = AT.area + LOGICAL_SPE_PROBLEM_OFFSET + u64::from(SPU_STATUS_OFFSET);
        load.effects.push(Effect::SharedReadIntent {
            range: ByteRange::new(GuestAddr::new(status), 4).expect("a word"),
            source: behind,
        });
        assert_eq!(rt.refused_spu_area_access(&load), None, "{row}");
        rt.commit_step(&mut load).expect("commit");
        assert!(!pending(&rt), "{row}");
        let area = &rt.spu_areas.0[&SPU];
        assert_eq!(area.interrupts.0[CLASS], 0, "{row}");
        assert_eq!(sent(&rt), [0_u64; 0], "{row}");
        assert_eq!(problem_word(&rt, SPU_STATUS_OFFSET), SPU_STATUS_R, "{row}");
        assert_eq!(problem_word(&rt, SPU_NPC_OFFSET), 0, "{row}");
        assert_eq!(
            problem_word(&rt, SPU_MBOX_STAT_OFFSET),
            0x0000_0400,
            "{row}"
        );

        assert_eq!(step(&mut rt), behind, "{row}");
        assert!(pending(&rt), "{row}");
        let area = &rt.spu_areas.0[&SPU];
        let shown = STOPPED | INT_STAT_MAILBOX | INT_STAT_MAILBOX_THRESHOLD;
        assert_eq!(area.interrupts.0[CLASS], shown, "{row}");
        assert_eq!(sent(&rt), [CLASS as u64], "{row}");
        assert_eq!(problem_word(&rt, SPU_STATUS_OFFSET), SPU_STATUS_P, "{row}");
        assert_eq!(
            problem_word(&rt, SPU_MBOX_STAT_OFFSET),
            0x0001_0401,
            "{row}"
        );
        assert_eq!(thread_1.borrow().raisers, [ExternalRaiser::Handler]);
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        assert_eq!(problem_word(&rt, SPU_NPC_OFFSET), 0x40, "{row}");
        assert_eq!(
            rt.registry.effective_status(spu),
            Some(UnitStatus::Finished)
        );

        // A load after the step takes the message that the area now shows.
        let mut load = rt.step().expect("a step");
        assert_eq!(load.unit, behind, "{row}");
        let out = AT.area + LOGICAL_SPE_PROBLEM_OFFSET + u64::from(SPU_OUT_MBOX_OFFSET);
        load.effects.push(Effect::SharedReadIntent {
            range: ByteRange::new(GuestAddr::new(out), 4).expect("a word"),
            source: behind,
        });
        assert_eq!(rt.refused_spu_area_access(&load), None, "{row}");
        rt.commit_step(&mut load).expect("commit");
        let counts = problem_word(&rt, SPU_MBOX_STAT_OFFSET);
        assert_eq!(counts, 0x0001_0400, "{row}");
    }
}

#[test]
fn a_new_storage_limit_after_a_kept_spu_step_does_not_change_the_bytes_that_the_step_shows() {
    // The step ends at 20 and stores past the new limit, which a thread stores
    // at 30. The third clock is before both.
    let mut rt = runtime_with_masked_stop();
    let spu = start_spu(&mut rt, 20);
    let (kernel, _) = spawn(&mut rt, 0, vec![Step::Idle(30)], None, KERNEL_MSR, 0);
    let script = vec![Step::Idle(1), Step::Idle(50)];
    let (behind, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
    assert_eq!(step(&mut rt), spu);
    let mut store = rt.step().expect("a step");
    assert_eq!(store.unit, kernel);
    let limit = AT.area + LOGICAL_SPE_PRIV2_OFFSET + SPU_LSLR_OFFSET;
    store.effects.push(Effect::shared_write(
        ByteRange::new(GuestAddr::new(limit), 8).expect("a doubleword"),
        WritePayload::from_slice(&u64::from(STORED_AT - 1).to_be_bytes()),
        kernel,
        GuestTicks::ZERO,
    ));
    rt.commit_step(&mut store).expect("commit");
    assert!(!rt.held_inputs.is_empty());
    let unit = rt.registry.get(spu).expect("the SPU");
    assert_eq!(unit.local_storage_limit(), Some(STORED_AT - 1));

    assert_eq!(step(&mut rt), behind);
    assert_eq!(step(&mut rt), behind);

    assert!(rt.held_inputs.is_empty());
    let window = ByteRange::new(GuestAddr::new(AT.area + u64::from(STORED_AT)), 16);
    let window = rt.memory.read(window.expect("a range"));
    assert_eq!(window.as_deref(), Some(&STORED[..]));
}

#[test]
fn the_area_of_an_spu_that_no_spe_held_shows_a_kept_step_at_its_end() {
    let mut rt = runtime(PLUG_BIT);
    open_stopped_spu(&mut rt);
    let script = vec![Step::Idle(1), Step::Idle(14), Step::Idle(50)];
    let (behind, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
    let spu = start_spu(&mut rt, 20);
    assert_eq!(step(&mut rt), behind);
    assert_eq!(step(&mut rt), spu);

    assert_eq!(step(&mut rt), behind);
    assert!(!rt.held_inputs.is_empty());
    assert_eq!(step(&mut rt), behind);

    let window =
        ByteRange::new(GuestAddr::new(AT.area + u64::from(STORED_AT)), 16).expect("a range");
    assert_eq!(rt.memory.read(window).as_deref(), Some(&STORED[..]));
    let spu = rt.registry.get(spu).expect("the SPU");
    assert_eq!(
        spu.read_local_store(STORED_AT, 16).as_deref(),
        Ok(&STORED[..])
    );
}

#[test]
fn a_hypercall_before_a_kept_spu_interrupt_leaves_it_unsent() {
    for shown in [0, STOPPED] {
        let row = format!("status {shown}");
        let plain = [GET_LOGICAL_PPE_ID, 0, 0, 0, 0, 0, 0, 0, 0];
        let kept = kept_before_call(shown != 0, plain);
        let (mut rt, behind, thread_1) = (kept.rt, kept.behind, kept.thread_1);

        assert_eq!(step(&mut rt), behind, "{row}");
        assert!(rt.registry.has_syscall_return(behind), "{row}");
        let area = &rt.spu_areas.0[&SPU];
        assert_eq!(area.interrupts.0[CLASS] & STOPPED, shown, "{row}");
        assert_eq!(sent(&rt), [0_u64; 0], "{row}");

        assert_eq!(step(&mut rt), behind, "{row}");
        assert!(pending(&rt), "{row}");
        let area = &rt.spu_areas.0[&SPU];
        assert_eq!(area.interrupts.0[CLASS] & STOPPED, STOPPED, "{row}");
        assert_eq!(sent(&rt), [CLASS as u64], "{row}");
        assert!(rt.held_inputs.is_empty(), "{row}");
        assert_eq!(thread_1.borrow().raisers, [ExternalRaiser::Handler]);
    }
}

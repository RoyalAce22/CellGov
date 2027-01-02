//! Dispatches `sc` with LEV = 1 and applies the hypervisor's answer.
//!
//! Memory writes, page table loads, and DMA window changes apply during
//! dispatch. Return registers arrive on the caller's next step, after a
//! wake if the answer pauses the caller. A refusal stops
//! [`Runtime::step`].
//!
//! The dispatch waits while a runnable clock is before the call; see
//! [`super::held_inputs`].

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    CompareFields, CompareResult, ExecutionStepResult, ExternalRaiser, UnitStatus, CTR_WRITE,
    LR_WRITE,
};
use cellgov_lv1::{
    cost, CallerTranslation, Compare, ExternalRaise, HypercallAnswer, HypercallDisposition,
    HypercallRefusal, HypercallRequest, MediatedEntry, MediatedTake, PageTableLoad,
    PausedThreadState, ReturnCtr, ReturnPair, RunningThread, RunningThreads, SavedMsrs,
    ThreadInterrupt, ThreadResume, UnsourcedWrite, PAGE_TABLE_STORAGE_BASE,
    PAGE_TABLE_STORAGE_BYTES,
};
use cellgov_mem::{ByteRange, DmaWindowChange, UnsourcedOrigin};
use cellgov_ps3_abi::hw::ppu::PPU_TIME_BASE_ORIGIN;
use cellgov_ps3_abi::hw::ppu_interrupt::{SRR1_MEDIATED_EXTERNAL, VECTOR_EXTERNAL};
use cellgov_ps3_abi::lv1::call::{LOGICAL_CONSOLE_SEND_MAX, MAX_OUTPUTS, SET_DABR};
use cellgov_ps3_abi::lv1::interrupt_mask::{external_interrupt_msr, EXTERNAL_INTERRUPT_VECTOR};
use cellgov_time::{ticks_to_tb, GuestTicks};
use cellgov_trace::{HostWriter, TraceRecord, TracedHypercallDisposition, CONSOLE_RECORD_BYTES};

use crate::registry::UnitRegistry;
use crate::runtime::calls::{CallNumber, CallRecord};
use crate::runtime::held_inputs::Call;
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::spu_commands::SpuMfcStop;
use crate::runtime::types::RuntimeMode;
use crate::runtime::Runtime;

// Each console send fits the console record that traces it.
const _: () = assert!(LOGICAL_CONSOLE_SEND_MAX <= CONSOLE_RECORD_BYTES);

impl Runtime {
    /// Answers the hypercall `source` yielded in `result`, as CellGov's
    /// hypervisor, and traces its entry.
    pub(in crate::runtime) fn dispatch_hypercall(
        &mut self,
        result: &ExecutionStepResult,
        source: UnitId,
    ) {
        if let Some(call) = Call::of(result, self.steps_taken) {
            self.answer_hypercall(&call, source);
        }
    }

    /// Answers the hypercall `call` that `source` made at the runtime's time,
    /// and records and traces it.
    ///
    /// `source` took no step after the call.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when the answer changes a routed device line. A
    /// kept rise would then hide the change from an earlier reader.
    pub(in crate::runtime) fn answer_hypercall(&mut self, call: &Call, source: UnitId) {
        let lines = cfg!(debug_assertions).then(|| self.device_lines_now());
        let request = HypercallRequest {
            unit: source,
            number: call.number,
            inputs: call.inputs,
            pc: call.pc,
            lr: call.lr,
            thread: self.registry.get(source).and_then(|u| u.ppe_thread()),
            problem_state: self
                .registry
                .get(source)
                .is_some_and(|u| u.in_problem_state()),
            tick: self.time,
            // Each step publishes the time base its unit read, so the
            // run's time base bounds every read of the caller.
            time_base: self.time_base,
        };
        let caller = if self
            .registry
            .get(source)
            .is_some_and(|u| u.takes_page_table())
        {
            CallerTranslation::Loads
        } else {
            CallerTranslation::Refuses
        };
        let space = self.spaces.space_of(source);
        let storage =
            crate::runtime::spaces::resolve_space_memory(&self.memory, &self.spaces, space);
        let msrs = saved_msrs(&self.registry);
        let paused = self.hypervisor.groups().interrupt().paused();
        let running = running_threads(&self.registry, paused, request.tick, self.time_base);
        let levels = self.levels_before_later_rises();
        let disposition = self
            .hypervisor
            .dispatch_with_levels(&request, caller, storage, &msrs, &running, levels);
        // get_rtc gives the guest a time base that lv1 read, so no later read
        // of a unit can be below it.
        if let Some(read) = self.hypervisor.groups().partition().clock_read() {
            self.time_base = self.time_base.max(read.time_base);
        }
        if self.mode != RuntimeMode::FaultDriven {
            self.trace.record(&TraceRecord::HypercallEntered {
                unit: source,
                number: request.number,
                args: request.inputs,
                pc: request.pc,
                thread: request.thread,
                disposition: traced_disposition(&disposition),
                time: request.tick,
            });
        }
        self.note_call(CallRecord {
            number: CallNumber::Hypercall(request.number),
            unit: source,
            thread: request.thread,
            problem_state: request.problem_state,
            step: call.step,
            args: request.inputs,
            pc: Some(request.pc),
            outcome: disposition.outcome(&request, self.hypervisor.firmware()),
            first_at_site: false,
            result: None,
        });
        if let HypercallDisposition::Answered(answer) = disposition {
            self.apply_hypercall_answer(&request, answer);
        }
        debug_assert!(
            lines.is_none_or(|lines| lines == self.device_lines_now()),
            "hypercall {} changed a device line, but only the batch of a commit notes its change \
             for the kept rises",
            request.number
        );
    }

    /// Applies `answer` to the caller of `request`.
    fn apply_hypercall_answer(&mut self, request: &HypercallRequest, answer: HypercallAnswer) {
        let unit = request.unit;
        let tracing = self.mode != RuntimeMode::FaultDriven;
        if let (true, Some(write)) = (tracing, &answer.console) {
            let mut bytes = [0u8; CONSOLE_RECORD_BYTES];
            bytes[..write.bytes().len()].copy_from_slice(write.bytes());
            self.trace.record(&TraceRecord::HypervisorConsole {
                unit,
                console: write.console,
                len: write.len,
                bytes,
            });
        }
        self.apply_hypervisor_writes(unit, &answer.effects);
        self.restart_gpu_channels(&answer.effects);
        self.mark_unsourced_writes(request, &answer.unsourced);
        if let Some(load) = answer.page_table {
            self.load_page_table(unit, load);
        }
        self.apply_dma_windows(unit, &answer.dma_windows);
        if request.number == SET_DABR {
            self.give_data_breakpoint(request);
        }
        let written = match answer.outputs() {
            Some(outputs) => {
                for (reg, value) in (4u8..).zip(outputs) {
                    self.registry.push_register_write(unit, reg, value);
                }
                MAX_OUTPUTS
            }
            None => 0,
        };
        self.apply_return_registers(request, &answer);
        let status = answer.r3;
        self.note_hypercall_return(status);
        if tracing {
            self.trace.record(&TraceRecord::HypercallReturned {
                unit,
                status,
                outputs: answer.outputs().unwrap_or_default(),
                written,
                untimed: cost(request.number).is_none(),
                time: self.time,
            });
        }
        self.registry.set_syscall_return(unit, status);
        if answer.clears_decrementer {
            self.clear_decrementer(unit, self.time.max(self.registry.clock(unit)));
        }
        if answer.pauses_caller {
            self.registry
                .set_status_override(unit, cellgov_exec::UnitStatus::Blocked);
            self.queue_decrementer_wake(unit, &answer);
        } else if answer.outputs().is_some() {
            self.set_external_exception(unit, answer.external);
        }
        for resume in &answer.resumed {
            self.resume_paused_thread(resume);
        }
        for interrupt in &answer.interrupted {
            self.interrupt_running_thread(interrupt);
        }
    }

    /// Gives the caller of `request` the DABR and the DABRX that the
    /// hypervisor keeps for its thread, if a call set them.
    ///
    /// A unit with no supervisor registers takes no breakpoint: the
    /// runtime logs an invariant break, and its accesses match nothing.
    fn give_data_breakpoint(&mut self, request: &HypercallRequest) {
        let dabrs = self.hypervisor.groups().partition().dabrs();
        let Some(kept) = request.thread.and_then(|thread| dabrs.thread(thread)) else {
            return;
        };
        let unit = request.unit;
        let taken = self
            .registry
            .get_mut(unit)
            .is_some_and(|u| u.set_data_breakpoint(kept.dabr, kept.dabrx));
        if !taken {
            self.lv2_host.log_invariant_break(
                "dispatch.hypervisor_data_breakpoint_refused",
                format_args!("{unit:?} took no data address breakpoint {kept:x?}"),
            );
        }
    }

    /// The unit that runs the PPE hardware thread `thread`, or `None`.
    fn unit_of_thread(&self, thread: u8) -> Option<UnitId> {
        self.registry
            .iter()
            .find(|(_, u)| u.ppe_thread() == Some(thread))
            .map(|(id, _)| id)
    }

    /// Queues the modeled result of a running thread's interprocessor interrupt.
    ///
    /// Clears only the old mediated exception. This preserves an earlier
    /// direct exception for delivery at an instruction boundary.
    ///
    /// The thread loses its reservation, also when the handler raises
    /// nothing. An interrupt that clears DEC writes zero at the clock and
    /// time base at which [`running_threads`] read DEC.
    ///
    /// # Panics
    ///
    /// Panics in a debug build where [`Self::assert_input_in_order`] does. The
    /// thread would take the interrupt before its tick.
    ///
    /// Facts: `lv1.interrupt.reservation_loss.1`, `lv1.interrupt.raise_function.6`, `lv1.interrupt.mediated_external_interrupt_take.2`, `lv1.interrupt.mediated_external_interrupt_take.4`, `lv1.interrupt.mediated_external_interrupt_take.5`.
    pub(in crate::runtime) fn interrupt_running_thread(&mut self, interrupt: &ThreadInterrupt) {
        let Some(unit) = self.unit_of_thread(interrupt.thread) else {
            self.lv2_host.log_invariant_break(
                "dispatch.hypervisor_signalled_thread_missing",
                format_args!("no unit runs the signalled PPE thread {}", interrupt.thread),
            );
            return;
        };
        // An event of this tick, such as a transfer, can have woken a unit
        // whose clock still gives the tick at which it parked.
        self.registry.sync_clocks(self.time);
        self.assert_input_in_order();
        self.drop_reservation(unit);
        if interrupt.clears_decrementer {
            self.clear_decrementer(unit, self.time.max(self.registry.clock(unit)));
        }
        if let Some(registered) = self.registry.get_mut(unit) {
            // A unit with no supervisor registers holds no exception.
            let _ = registered.clear_mediated_external_exception();
        }
        self.raise_exception_on(unit, interrupt.external, ExternalRaiser::Handler);
    }

    /// Wakes a paused PPE thread and cancels its queued decrementer wake.
    ///
    /// An interrupt delivery replaces the queued r11 and r12 values.
    /// If [`ThreadResume::cr0`] gives a value, it replaces the queued CR0.
    /// A resume that clears DEC writes zero at the later of the runtime's
    /// time and the unit's clock, with the runtime's time base as a lower
    /// bound. For a plug wake, the expiry test reads the same time base from
    /// [`running_threads`].
    ///
    /// When the thread's decrementer wake is also due, the resume clears DEC,
    /// although DEC reads 0 and not a negative value at that tick. lv1 takes
    /// the interrupt first and reads DEC after it, and CellGov charges no
    /// time for the interrupt.
    ///
    /// Facts: `topic:lv1.dispatch.interrupt_order`.
    pub(in crate::runtime) fn resume_paused_thread(&mut self, resume: &ThreadResume) {
        let Some(unit) = self.unit_of_thread(resume.thread) else {
            self.lv2_host.log_invariant_break(
                "dispatch.hypervisor_woken_thread_missing",
                format_args!("no unit runs the woken PPE thread {}", resume.thread),
            );
            return;
        };
        let resume = ThreadResume {
            clears_decrementer: resume.clears_decrementer
                || self.timer_wakes.decrementer_is_due(unit, self.time),
            ..*resume
        };
        self.timer_wakes.cancel(unit);
        if resume.clears_decrementer {
            self.clear_decrementer(unit, self.time.max(self.registry.clock(unit)));
        }
        if let Some(cr0) = resume.cr0() {
            self.registry.set_compare_cr0(unit, compare_result(cr0));
        }
        self.registry.clear_status_override(unit);
        // The wake makes another unit runnable, which the scheduler's
        // notice of this step reports.
        self.step_woke_others = true;
        if let Some(delivery) = resume.external.and_then(ExternalRaise::delivery) {
            self.registry.push_register_write(unit, 11, delivery.vector);
            self.registry.push_register_write(unit, 12, delivery.msr);
        }
        self.set_external_exception(unit, resume.external);
        // The thread runs from this tick on. A later event of the tick can
        // interrupt it, and reads its clock.
        self.registry.sync_clocks(self.time);
    }

    /// Writes DEC = 0 to `unit` at `tick` and the runtime's time base.
    ///
    /// If the unit takes no write, the runtime logs an invariant break and
    /// the thread keeps its decrementer.
    fn clear_decrementer(&mut self, unit: UnitId, tick: GuestTicks) {
        let time_base = self.time_base;
        let written = self
            .registry
            .get_mut(unit)
            .is_some_and(|registered| registered.write_decrementer(0, tick, time_base));
        if !written {
            self.lv2_host.log_invariant_break(
                "dispatch.hypervisor_decrementer_write_refused",
                format_args!("{unit:?} took no DEC = 0 write, so it keeps its decrementer"),
            );
        }
    }

    /// Clears both pending external exceptions, then queues `raise` if present.
    ///
    /// The exception stays pending until the thread takes it or a later
    /// return clears it. In release builds, a refused raise logs an invariant
    /// break and loses the interrupt.
    ///
    /// # Panics
    ///
    /// Panics in a debug build if the unit refuses the raise.
    ///
    /// Facts: `lv1.interrupt.return_s_external_interrupt_raise.1`, `lv1.interrupt.return_s_external_interrupt_raise.6`.
    fn set_external_exception(&mut self, unit: UnitId, raise: Option<ExternalRaise>) {
        let Some(registered) = self.registry.get_mut(unit) else {
            return;
        };
        // A unit with no supervisor registers holds no exception.
        let _ = registered.clear_external_exception();
        let _ = registered.clear_mediated_external_exception();
        self.raise_exception_on(unit, raise, ExternalRaiser::Return);
    }

    /// Gives `unit` the exception that `raiser` raises for `raise`, and clears none.
    ///
    /// If the unit takes no exception, the runtime logs an invariant break
    /// and the interrupt is lost.
    ///
    /// # Panics
    ///
    /// Panics in a debug build where the unit takes no raised exception.
    fn raise_exception_on(
        &mut self,
        unit: UnitId,
        raise: Option<ExternalRaise>,
        raiser: ExternalRaiser,
    ) {
        let Some(registered) = self.registry.get_mut(unit) else {
            return;
        };
        let raised = match raise {
            None => return,
            Some(ExternalRaise::Deliver(_)) => registered.raise_external_exception(raiser),
            Some(ExternalRaise::Mediated) => registered.raise_mediated_external_exception(),
        };
        if !raised {
            debug_assert!(false, "{unit:?} took no external exception");
            self.lv2_host.log_invariant_break(
                "dispatch.hypervisor_external_exception_refused",
                format_args!("{unit:?} took no external exception, so its interrupt is lost"),
            );
        }
    }

    /// Clears the exception of the external interrupt that `source` takes.
    ///
    /// A direct interrupt keeps a mediated exception, which lv1 raised
    /// after it entered the vector. A direct interrupt drops no reservation
    /// here, because lv1 ran when it raised the direct exception.
    ///
    /// For a mediated interrupt, the hypervisor reads DEC at the unit's
    /// boundary time base for its current clock. It then selects the external
    /// vector or resumes at the interrupted instruction. For an accepted take
    /// with a negative DEC, this method writes DEC = 0 at that time base. A refusal
    /// selects the vector and stops the next step. The thread loses its
    /// reservation on each of these paths.
    ///
    /// Facts: `lv1.interrupt.reservation_loss.1`, `lv1.interrupt.mediated_external_interrupt_take.2`.
    pub(in crate::runtime) fn end_external_interrupt(
        &mut self,
        result: &ExecutionStepResult,
        source: UnitId,
    ) {
        let Some(interrupt) = result
            .local_diagnostics
            .interrupt
            .filter(|interrupt| interrupt.vector == VECTOR_EXTERNAL)
        else {
            return;
        };
        let at = self.registry.clock(source);
        let Some(registered) = self.registry.get_mut(source) else {
            return;
        };
        // A unit with no supervisor registers takes no interrupt.
        let _ = registered.clear_external_exception();
        if interrupt.srr1 & SRR1_MEDIATED_EXTERNAL != SRR1_MEDIATED_EXTERNAL {
            return;
        }
        let _ = registered.clear_mediated_external_exception();
        let take = MediatedTake {
            unit: source,
            thread: registered.ppe_thread(),
            srr0: interrupt.srr0,
            srr1: interrupt.srr1,
            decrementer: registered
                .boundary_registers(at, self.time_base)
                .map(|regs| regs.dec),
        };
        self.drop_reservation(source);
        let space = self.spaces.space_of(source);
        let storage =
            crate::runtime::spaces::resolve_space_memory(&self.memory, &self.spaces, space);
        // The hypervisor keeps a refusal, and the next step stops the run
        // with it.
        let entry = self.hypervisor.take_mediated_external(&take, storage);
        if let Ok(
            MediatedEntry::Resume {
                clears_decrementer: true,
            }
            | MediatedEntry::Vector {
                clears_decrementer: true,
            },
        ) = entry
        {
            self.clear_decrementer(source, at);
        }
        let Some(registered) = self.registry.get_mut(source) else {
            return;
        };
        let moved = match entry {
            Ok(MediatedEntry::Resume { .. }) => registered.resume_from_mediated_take(),
            Ok(MediatedEntry::Vector { .. }) | Err(_) => {
                registered.enter_mediated_external_vector()
            }
        };
        if !moved {
            // A unit that took the interrupt holds supervisor registers.
            debug_assert!(
                false,
                "{source:?} took a mediated interrupt it cannot leave"
            );
            self.lv2_host.log_invariant_break(
                "dispatch.hypervisor_mediated_take_unmoved",
                format_args!(
                    "{source:?} took a mediated interrupt but holds no supervisor registers"
                ),
            );
        }
    }

    /// Gives the caller of `request` the r0, r11, r12, LR, CTR and CR
    /// fields that lv1's return for `answer` leaves, and drops its
    /// reservation where that return clears it.
    ///
    /// The return through `hrfid` gives r11 and r12 the SRR0 and SRR1 of
    /// the caller's `sc`. A unit that is not a processor thread gives
    /// none: the runtime then logs an invariant break, and r11 and r12
    /// keep their values.
    ///
    /// A return whose CTR CellGov does not know leaves the caller's CTR.
    /// CellGov then does not know either whether lv1 writes DEC = 0 for a
    /// negative decrementer, and the caller keeps its decrementer.
    /// The runtime records the unknown CTR at the site
    /// `dispatch.hypervisor_return_ctr_unknown` and does not stop the run.
    ///
    /// # Panics
    ///
    /// Panics in a debug build where the unit gives no SRR0 and SRR1.
    fn apply_return_registers(&mut self, request: &HypercallRequest, answer: &HypercallAnswer) {
        let unit = request.unit;
        let returned = answer.return_registers(request, self.hypervisor.firmware());
        if returned.clears_reservation {
            self.drop_reservation(unit);
        }
        if let Some(lr) = returned.lr {
            self.registry.push_register_write(unit, LR_WRITE, lr);
        }
        match returned.ctr {
            ReturnCtr::Kept => {}
            ReturnCtr::Value(ctr) => self.registry.push_register_write(unit, CTR_WRITE, ctr),
            ReturnCtr::Unknown => self.lv2_host.log_call_break(
                "dispatch.hypervisor_return_ctr_unknown",
                CallNumber::Hypercall(request.number),
                format_args!(
                    "from {unit:?} returns an unknown CTR; the caller keeps its CTR, and keeps \
                     a negative decrementer that lv1 may set to 0"
                ),
            ),
        }
        self.registry.push_register_write(unit, 0, returned.r0);
        let pair = match returned.r11_r12 {
            ReturnPair::Values { r11, r12 } => Some((r11, r12)),
            ReturnPair::SaveRestore => self
                .registry
                .get(unit)
                .and_then(|u| u.system_call_save_restore())
                .map(|s| (s.srr0, s.srr1)),
        };
        if let Some((r11, r12)) = pair {
            self.registry.push_register_write(unit, 11, r11);
            self.registry.push_register_write(unit, 12, r12);
        } else {
            debug_assert!(false, "{unit:?} gives no SRR0 and SRR1 for its hypercall");
            self.lv2_host.log_invariant_break(
                "dispatch.hypervisor_save_restore_missing",
                format_args!("{unit:?} gives no SRR0 and SRR1 for its hypercall"),
            );
        }
        self.registry
            .set_compare_fields(unit, compare_fields(&returned.cr));
    }

    /// Loads the page table and large page sizes into the caller and every
    /// other unit with supervisor registers.
    ///
    /// The hypervisor refuses an address space selection from a caller that
    /// does not take the load. A refusal by the caller here is thus an
    /// invariant break. A release build logs it and loads no other unit. If
    /// another unit refuses, it keeps its page table settings.
    ///
    /// [CBE-Handbook p:297 s:10.2] The two PPE threads run in one logical-partition context and share its virtual-memory-mapping tables.
    ///
    /// # Panics
    ///
    /// Panics in a debug build if the caller refuses the load.
    fn load_page_table(&mut self, unit: UnitId, load: PageTableLoad) {
        let loaded = self
            .registry
            .get_mut(unit)
            .is_some_and(|u| u.load_page_table(load.sdr1, load.lb));
        if !loaded {
            debug_assert!(false, "{unit:?} refused the page table load {load:?}");
            self.lv2_host.log_invariant_break(
                "dispatch.hypervisor_page_table_refused",
                format_args!("{unit:?} refused the page table load {load:?}"),
            );
            return;
        }
        for (_, other) in self.registry.iter_mut().filter(|(id, _)| *id != unit) {
            // A unit with no supervisor registers refuses, and keeps its state.
            let _ = other.load_page_table(load.sdr1, load.lb);
        }
    }

    /// Applies the DMA window changes of a hypercall answer for `unit` to
    /// the memory of `unit`'s space, in order.
    ///
    /// The hypervisor refuses an answer that a register file cannot
    /// settle, so a refusal by the memory here is an invariant break. The
    /// runtime logs it and applies none of the remaining changes.
    ///
    /// # Panics
    ///
    /// Panics in a debug build where the memory refuses a change.
    pub(in crate::runtime) fn apply_dma_windows(
        &mut self,
        unit: UnitId,
        changes: &[DmaWindowChange],
    ) {
        if changes.is_empty() {
            return;
        }
        let space = self.spaces.space_of(unit);
        let mem = crate::runtime::spaces::resolve_space_memory_for_write(
            &mut self.memory,
            &mut self.spaces,
            space,
        );
        for &change in changes {
            if let Err(err) = mem.apply_dma_window_change(change) {
                debug_assert!(
                    false,
                    "a hypercall answer for {unit:?} carries {change:?}: {err}"
                );
                self.lv2_host.log_invariant_break(
                    "dispatch.hypervisor_window_change_refused",
                    format_args!(
                        "a hypercall answer for {unit:?} carries {change:?}, which the memory \
                         refuses: {err}; it and the later changes do not land"
                    ),
                );
                return;
            }
        }
    }

    /// Lands the memory writes of a hypercall answer for `unit`, all or
    /// none, at their real addresses in `unit`'s space.
    ///
    /// A handler emits only `SharedWriteIntent`. On another effect, or on
    /// a write the space refuses, this drops every write and logs an
    /// invariant break.
    ///
    /// # Panics
    ///
    /// Panics in a debug build where it drops the writes.
    fn apply_hypervisor_writes(&mut self, unit: UnitId, effects: &[Effect]) {
        let space = self.spaces.space_of(unit);
        self.land_hypervisor_writes(space, unit, effects);
    }

    /// Lands the writes of the answer to `request` whose bytes no source
    /// gives, at their real addresses in the caller's space.
    ///
    /// Each write is a host write of the hypervisor, but the tap gets no
    /// report, because no byte has a known value. On a write that the space
    /// refuses, this logs an invariant break and lands none of the rest.
    ///
    /// A write over the source of a transfer that the MFC of a physical SPU
    /// holds stops the run ([`SpuMfcStop::UnsourcedMainStorage`]).
    ///
    /// # Panics
    ///
    /// Panics in a debug build in one of these cases:
    /// - the space refuses a write;
    /// - a write reaches a shared view, whose other views would keep a known value;
    /// - a queued transfer that reads the bytes is behind no SPU area;
    /// - a write reaches the storage of lv1's page tables, where a table search
    ///   would stop as if no storage held the entry.
    fn mark_unsourced_writes(&mut self, request: &HypercallRequest, writes: &[UnsourcedWrite]) {
        let unit = request.unit;
        let space = self.spaces.space_of(unit);
        for &UnsourcedWrite { range, what } in writes {
            debug_assert!(
                range.start().raw() + range.length() <= PAGE_TABLE_STORAGE_BASE
                    || range.start().raw() >= PAGE_TABLE_STORAGE_BASE + PAGE_TABLE_STORAGE_BYTES,
                "hypercall {} left {what} in lv1's page table storage: the table search must \
                 first name an unsourced entry",
                request.number
            );
            self.guard_unreplicated_write(
                "dispatch.hypervisor_unsourced_write_targets_shared_view",
                "unsourced hypervisor write",
                "unsourced bytes",
                space,
                range,
            );
            let mem = crate::runtime::spaces::resolve_space_memory_for_write(
                &mut self.memory,
                &mut self.spaces,
                space,
            );
            let origin = UnsourcedOrigin {
                hypercall: request.number,
                what,
            };
            if let Err(err) = mem.mark_unsourced(range, origin) {
                debug_assert!(
                    false,
                    "hypercall {} left {what} for {unit:?}, which the space refuses: {err}",
                    request.number
                );
                self.lv2_host.log_call_break(
                    "dispatch.hypervisor_unsourced_write_refused",
                    CallNumber::Hypercall(request.number),
                    format_args!(
                        "left {what} for {unit:?}, which the space refuses: {err}; it and the \
                         later ones do not land"
                    ),
                );
                return;
            }
            self.record_host_write(HostWriter::Hypervisor, space, range, Some(unit));
            if space == AddressSpaceId::BOOT {
                self.stop_at_queued_reader(range, origin);
            }
        }
    }

    /// Stops the run when the MFC of a physical SPU holds a transfer that
    /// reads a byte of `range`, which `origin` left with no known value.
    fn stop_at_queued_reader(&mut self, range: ByteRange, origin: UnsourcedOrigin) {
        let reader = self.dma_queue.pending().find_map(|(transfer, payloaded)| {
            let source = transfer.request().main_storage_read(payloaded)?;
            source.overlaps(range).then(|| {
                let first = source.start().max(range.start());
                (transfer.issuer(), first.raw())
            })
        });
        let Some((unit, real)) = reader else {
            return;
        };
        let spu = self.spu_areas.spu_of(unit);
        debug_assert!(
            spu.is_some(),
            "{origin:?}, which a transfer of {unit:?} reads: only a unit behind an SPU area \
             queues one in a run whose hypervisor enables an SPE"
        );
        let stop = SpuMfcStop::UnsourcedMainStorage { real, origin };
        self.refuse_spu_mfc(spu.unwrap_or_default(), stop);
    }

    /// Lands the memory writes of a hypervisor answer that `unit` carries,
    /// all or none, at their real addresses in `space`, as
    /// [`Self::apply_hypervisor_writes`] does.
    pub(in crate::runtime) fn land_hypervisor_writes(
        &mut self,
        space: AddressSpaceId,
        unit: UnitId,
        effects: &[Effect],
    ) {
        if effects.is_empty() {
            return;
        }
        let mem = crate::runtime::spaces::resolve_space_memory(&self.memory, &self.spaces, space);
        if let Some(effect) = super::host_write::refused_answer_effect(mem, effects) {
            debug_assert!(false, "hypervisor answer carries {effect:?}");
            self.lv2_host.log_invariant_break(
                "dispatch.hypervisor_write_refused",
                format_args!(
                    "a hypercall answer for {unit:?} carries {effect:?}, which the space \
                     refuses or no handler emits; none of its writes land"
                ),
            );
            return;
        }
        for effect in effects {
            let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
                continue;
            };
            let written = self.host_write(
                HostWriter::Hypervisor,
                space,
                *range,
                bytes.bytes(),
                Some(unit),
            );
            if let Err(err) = written {
                self.lv2_host.log_invariant_break(
                    "dispatch.hypervisor_write_failed",
                    format_args!(
                        "a validated hypercall write for {unit:?} at {:#x} failed: {err}",
                        range.start().raw()
                    ),
                );
            }
        }
        self.route_spu_privilege_1_stores(space, effects);
    }
}

/// The SRR1 that each PPE hardware thread's `sc` sets, as lv1 saves it.
///
/// A thread with no unit that gives a save/restore pair keeps a `None`
/// slot.
pub(in crate::runtime) fn saved_msrs(registry: &UnitRegistry) -> SavedMsrs {
    let mut msrs = SavedMsrs::default();
    for (_, unit) in registry.iter() {
        let (Some(thread), Some(save)) = (unit.ppe_thread(), unit.system_call_save_restore())
        else {
            continue;
        };
        if let Some(slot) = msrs.0.get_mut(usize::from(thread)) {
            *slot = Some(save.srr1);
        }
    }
    msrs
}

/// Returns the registers of each PPE hardware thread that is runnable or
/// that `paused` holds in a `pause`.
///
/// Reads DEC at the thread's boundary time base for the later of `tick`
/// and the unit's clock, with `time_base` as a lower bound.
///
/// The PC and MSR of a thread are those at its next instruction:
/// - A thread with an untaken direct external exception reports lv1's
///   vector and the MSR there. lv1 entered the vector when it raised the
///   exception.
/// - Another thread with a pending syscall return reports its saved SRR0
///   as PC.
///
/// A thread with no supervisor registers or required SRR0 has no slot.
///
/// Facts: `topic:lv1.dispatch.external_interrupt_raise`, `lv1.dispatch.external_interrupt_handler.10`.
pub(in crate::runtime) fn running_threads(
    registry: &UnitRegistry,
    paused: &PausedThreadState,
    tick: GuestTicks,
    time_base: u64,
) -> RunningThreads {
    let mut running = RunningThreads::default();
    for (id, unit) in registry.iter() {
        let Some(thread) = unit.ppe_thread() else {
            continue;
        };
        let runnable = registry.effective_status(id) == Some(UnitStatus::Runnable);
        if !runnable && paused.thread(thread).is_none() {
            continue;
        }
        let at = tick.max(registry.clock(id));
        let Some(regs) = unit.boundary_registers(at, time_base) else {
            continue;
        };
        let at_next = if unit.holds_external_exception() {
            Some((EXTERNAL_INTERRUPT_VECTOR, external_interrupt_msr(regs.msr)))
        } else if registry.has_syscall_return(id) {
            unit.system_call_save_restore()
                .map(|save| (save.srr0, regs.msr))
        } else {
            Some((regs.pc, regs.msr))
        };
        let (Some((pc, msr)), Some(slot)) = (at_next, running.0.get_mut(usize::from(thread)))
        else {
            continue;
        };
        *slot = Some(RunningThread {
            pc,
            msr,
            decrementer: regs.dec,
            // Each step publishes the time base that its unit read, so the
            // thread's own last read is not past the run's time base.
            time_base: PPU_TIME_BASE_ORIGIN
                .wrapping_add(ticks_to_tb(at.raw()))
                .max(time_base),
            tick: at,
        });
    }
    running
}

/// The CR fields of `cr`, as the caller's next step takes them.
fn compare_fields(cr: &[Option<Compare>; 8]) -> CompareFields {
    CompareFields(cr.map(|field| field.map(compare_result)))
}

fn compare_result(result: Compare) -> CompareResult {
    match result {
        Compare::Less => CompareResult::Less,
        Compare::Greater => CompareResult::Greater,
        Compare::Equal => CompareResult::Equal,
    }
}

fn traced_disposition(disposition: &HypercallDisposition) -> TracedHypercallDisposition {
    match disposition {
        HypercallDisposition::Answered(_) => TracedHypercallDisposition::Answered,
        HypercallDisposition::Refused(HypercallRefusal::Unmodelled { .. }) => {
            TracedHypercallDisposition::Unmodelled
        }
        HypercallDisposition::Refused(
            HypercallRefusal::ProblemState { .. }
            | HypercallRefusal::SpuInterrupt { .. }
            | HypercallRefusal::UnmodelledInput { .. }
            | HypercallRefusal::DeviceOwnedByte { .. }
            | HypercallRefusal::RepositoryNode { .. }
            | HypercallRefusal::RepositorySecondValueUnobserved { .. }
            | HypercallRefusal::SystemManagerRequest { .. }
            | HypercallRefusal::DispatcherRequest { .. }
            | HypercallRefusal::StorageCommand { .. }
            | HypercallRefusal::MediatedExternal { .. }
            | HypercallRefusal::DeviceInterrupt { .. }
            | HypercallRefusal::DisplayEvent { .. },
        ) => TracedHypercallDisposition::Refused,
        HypercallDisposition::Refused(HypercallRefusal::PartitionShutdown { .. }) => {
            TracedHypercallDisposition::PartitionShutdown
        }
    }
}

#[cfg(test)]
#[path = "tests/hypercall/hypercall_dispatch_tests.rs"]
mod hypercall_dispatch_tests;

#[cfg(test)]
#[path = "tests/hypercall/hypercall_vector_tests.rs"]
mod hypercall_vector_tests;

#[cfg(test)]
#[path = "tests/hypercall/hypercall_return_path_tests.rs"]
mod hypercall_return_path_tests;

#[cfg(test)]
#[path = "tests/hypercall/hypercall_return_ctr_tests.rs"]
mod hypercall_return_ctr_tests;

#[cfg(test)]
#[path = "tests/hypercall/hypercall_external_tests.rs"]
mod hypercall_external_tests;

#[cfg(test)]
#[path = "tests/hypercall/hypercall_signal_tests.rs"]
mod hypercall_signal_tests;

#[cfg(test)]
#[path = "tests/hypercall/hypercall_select_caller_tests.rs"]
mod hypercall_select_caller_tests;

#[cfg(test)]
#[path = "tests/hypercall/hypercall_data_breakpoint_tests.rs"]
mod hypercall_data_breakpoint_tests;

#[cfg(test)]
#[path = "tests/hypercall/hypercall_unsourced_tests.rs"]
mod hypercall_unsourced_tests;

#[cfg(test)]
#[path = "tests/hypercall/hypercall_unsourced_dma_tests.rs"]
mod hypercall_unsourced_dma_tests;

#[cfg(test)]
#[path = "tests/hypercall/hypercall_dma_window_tests.rs"]
mod hypercall_dma_window_tests;

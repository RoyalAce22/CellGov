//! The [`ExecutionUnit`] contract the runtime drives the SPU through,
//! with the fetch-decode-execute loop in `run_until_yield`.

use super::spu_unit::{SpuExecutionUnit, SpuSnapshot};
use super::step;
use crate::exec::{SpuFault, SpuStepOutcome};
use crate::fault_codes::{
    guest_fault, guest_fault_for, FAULT_LS_OUT_OF_RANGE, FAULT_UNIMPLEMENTED_INSN,
};
use crate::instruction::{SpuDecodeError, SpuInstruction};
use crate::state::SignalNotifyMode;
use crate::stop::SpuStopKind;
use crate::timing::IssueSlot;
use crate::{decode, exec};
use cellgov_effects::{Effect, FaultKind, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{
    BarrierKind, ChannelPort, ChannelStall, ExecutionContext, ExecutionStepResult, ExecutionUnit,
    LocalDiagnostics, OutMailboxes, ProblemStateError, RestartError, SignalNotifier, StallWake,
    StopRegisters, UnitStatus, UnsourcedChannels, YieldReason,
};
use cellgov_ps3_abi::hw::spu;
use cellgov_ps3_abi::hw::spu::SPU_STATUS_R;
use cellgov_ps3_abi::hw::spu_area::spu_channel_port;
use cellgov_ps3_abi::hw::spu_isa;
use cellgov_ps3_abi::hw::spu_issue::{SPU_GETLLAR_CYCLES, SPU_PUTLLC_CYCLES, SPU_PUTLLUC_CYCLES};
use cellgov_time::{Budget, GuestTicks, InstructionCost};

/// The guest tick at which the unit's cycle count reaches `cycles`.
///
/// The step starts at `start`, when the unit's cycle count is `base`
/// ticks.
fn tick_at(start: GuestTicks, base: u64, cycles: u64) -> GuestTicks {
    GuestTicks::new(
        start
            .raw()
            .saturating_add(cellgov_time::spu_cycles_to_ticks(cycles).saturating_sub(base)),
    )
}

impl SpuExecutionUnit {
    /// The guest ticks the step takes, from its start to now.
    ///
    /// `base` is the unit's cycle count, in ticks, when the step began.
    fn cost(&self, base: u64) -> InstructionCost {
        InstructionCost::new(
            cellgov_time::spu_cycles_to_ticks(self.pipeline.elapsed()).saturating_sub(base),
        )
    }

    /// The step's result, costed from `base` to now.
    #[inline]
    fn step_result(
        &self,
        base: u64,
        yield_reason: YieldReason,
        local_diagnostics: LocalDiagnostics,
        fault: Option<FaultKind>,
    ) -> ExecutionStepResult {
        ExecutionStepResult {
            yield_reason,
            consumed_cost: self.cost(base),
            local_diagnostics,
            fault,
            syscall_args: None,
        }
    }

    /// Ends the step before a fetch that reaches a local-store byte that
    /// nothing wrote, or `None` when the fetch can continue.
    #[inline]
    fn end_on_unwritten_fetch(&mut self, step_pc: u64, base: u64) -> Option<ExecutionStepResult> {
        let fetched = self.state.insn_addr(self.state.pc) as usize;
        let byte = self.state.unwritten_byte(fetched, 4)?;
        self.status = UnitStatus::Faulted;
        Some(self.step_result(
            base,
            YieldReason::Fault,
            LocalDiagnostics::with_pc_ea(step_pc, u64::from(byte)),
            Some(guest_fault_for(SpuFault::UnwrittenLocalStore(byte))),
        ))
    }

    /// Ends the step before an instruction that an interrupt possibly comes
    /// before, or `None` when the instruction can run. The count of the
    /// event status decides the interrupt.
    #[inline]
    fn end_on_unsourced_interrupt(
        &mut self,
        step_pc: u64,
        base: u64,
    ) -> Option<ExecutionStepResult> {
        let port = ChannelPort::Count(spu::SPU_RD_EVENT_STAT);
        if !self.state.interrupts_enabled() || self.state.has_source(port) {
            return None;
        }
        self.status = UnitStatus::Faulted;
        Some(self.step_result(
            base,
            YieldReason::Fault,
            LocalDiagnostics::with_pc(step_pc),
            Some(guest_fault_for(SpuFault::UnsourcedChannel(port))),
        ))
    }

    /// Adds the page table bytes that the translations of the MFC changed
    /// to `effects`.
    ///
    /// The MFC of an area sets R and C as it translates a command, before
    /// the command moves its bytes.
    #[inline]
    fn push_entry_writes(&mut self, effects: &mut Vec<Effect>) {
        effects.extend(
            self.state
                .take_entry_writes()
                .into_iter()
                .map(|(entry_byte, value)| {
                    let bytes = WritePayload::from_slice(&[value]);
                    Effect::shared_write(entry_byte, bytes, self.id, GuestTicks::ZERO)
                }),
        );
    }

    /// Ends the step on `raw`, a word that does not decode.
    #[inline]
    fn end_on_decode_error(
        &mut self,
        error: SpuDecodeError,
        raw: u32,
        step_pc: u64,
        base: u64,
    ) -> ExecutionStepResult {
        let diagnostics = LocalDiagnostics::with_pc(step_pc);
        match error {
            // [CBEA p:33 s:2.1.2] an SPU that meets an invalid instruction halts and records the event in its status register.
            // [CBEA p:93 s:8.5.2] I: invalid instruction detected, SPU stopped imprecisely.
            // [CBEA p:34 s:2.2.3] an optional instruction the implementation lacks is an illegal instruction.
            SpuDecodeError::Unassigned(_) | SpuDecodeError::AbsentOnCbe { .. } => {
                self.state.record_stop(SpuStopKind::InvalidInstruction, 0);
                self.status = UnitStatus::Finished;
                self.step_result(base, YieldReason::Finished, diagnostics, None)
            }
            SpuDecodeError::Unimplemented { .. } => {
                let row = spu_isa::row_for(raw).map_or(0, |(index, _)| index as u32);
                self.status = UnitStatus::Faulted;
                let fault = guest_fault(FAULT_UNIMPLEMENTED_INSN, row);
                self.step_result(base, YieldReason::Fault, diagnostics, Some(fault))
            }
        }
    }

    /// Records a barrier retired at `step_pc`, if the instruction is one.
    #[inline]
    fn note_barrier(&mut self, step_pc: u64, kind: Option<BarrierKind>) {
        if let Some(kind) = kind {
            self.barriers
                .push(cellgov_exec::RetiredBarrier { pc: step_pc, kind });
        }
    }

    /// Parks a stalled channel access, or retires any other yielding
    /// instruction and charges `atomic` cycles for an atomic store.
    #[inline]
    fn finish_yield(
        &mut self,
        insn: &SpuInstruction,
        slot: IssueSlot,
        step_pc: u64,
        trace: bool,
        reason: YieldReason,
        atomic: u64,
    ) {
        if reason == YieldReason::ChannelStall {
            // The access did not retire: PC stays on it, and the unit
            // names the channel for its waker. Any enabled event can
            // interrupt the wait, so every producer ends it.
            // [CBE-Handbook p:447 s:17.1.6] a blocked access stalls until the channel changes or the SPU is interrupted.
            self.stall = channel_stall(insn).map(|stall| ChannelStall {
                wake: if self.state.interruptible() {
                    StallWake::Event
                } else {
                    stall.wake
                },
                ..stall
            });
            return;
        }
        self.pipeline.retire(slot, None);
        // An atomic store takes the round trip the console measures.
        self.pipeline.charge(atomic);
        self.state.advance_pc();
        self.retire(step_pc, trace);
    }

    /// Retires a memory read; a refused read ends the step as a
    /// submitted DMA.
    #[inline]
    fn finish_memory_read(
        &mut self,
        completion: step::MemoryReadCompletion,
        slot: IssueSlot,
        step_pc: u64,
        trace: bool,
        base: u64,
    ) -> Option<ExecutionStepResult> {
        self.pipeline.retire(slot, None);
        if completion == step::MemoryReadCompletion::Refused {
            self.state.advance_pc();
            self.retire(step_pc, trace);
            let diagnostics = LocalDiagnostics::with_pc(step_pc);
            return Some(self.step_result(base, YieldReason::DmaSubmitted, diagnostics, None));
        }
        if completion == (step::MemoryReadCompletion::Read { acquired: true }) {
            // The getllar takes the round trip the console measures.
            self.pipeline.charge(SPU_GETLLAR_CYCLES);
        }
        self.state.advance_pc();
        None
    }
}

impl ExecutionUnit for SpuExecutionUnit {
    type Snapshot = SpuSnapshot;

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        self.status
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        // A stalled access retries from the same PC after wakeup.
        if self.stall.take().is_some() {
            self.pipeline.resume_after_park();
        }

        // A clock read belongs to the step that took it, and the entry
        // refresh can take one.
        self.state.channels.clock_read = false;
        step::enter_step(&mut self.state, self.id, ctx);

        // The budget bounds the instructions the step retires; the step
        // costs the guest ticks its cycles take, read from the unit's
        // whole run of cycles.
        let mut remaining = budget.raw();
        let start = ctx.current_tick();
        let base = cellgov_time::spu_cycles_to_ticks(self.pipeline.elapsed());
        effects.clear();
        let storage = exec::StepStorage {
            memory: ctx.memory(),
            area_mfc: ctx.area_mfc(),
        };

        let result = loop {
            // An interrupt lands at the cycle the next instruction could
            // issue in.
            self.state
                .set_clock(tick_at(start, base, self.pipeline.next_issue()));
            if step::take_pending_interrupt(&mut self.state) {
                // Entering the handler flushes the pipeline as a
                // mispredicted branch to address 0 does. No capture
                // times the entry.
                self.pipeline.redirect(self.state.pc);
            }
            let step_pc = self.state.pc as u64;
            if let Some(result) = self.end_on_unsourced_interrupt(step_pc, base) {
                break result;
            }
            let Some(raw) = self.state.fetch() else {
                self.status = UnitStatus::Faulted;
                let fault = guest_fault(FAULT_LS_OUT_OF_RANGE, self.state.pc);
                break self.step_result(
                    base,
                    YieldReason::Fault,
                    LocalDiagnostics::with_pc(step_pc),
                    Some(fault),
                );
            };
            if let Some(result) = self.end_on_unwritten_fetch(step_pc, base) {
                break result;
            }
            let insn = match decode::decode(raw) {
                Ok(i) => i,
                Err(e) => break self.end_on_decode_error(e, raw, step_pc, base),
            };

            // The instruction runs at the cycle it issues in.
            let slot = self.pipeline.plan(&self.state, raw, &insn);
            self.state.set_clock(tick_at(start, base, slot.cycle));
            // An atomic command on a line with a device-owned byte stops
            // before it changes the reservation or the atomic status.
            let outcome = match exec::owned_atomic_byte(&insn, &self.state, ctx.memory()) {
                Some(addr) => SpuStepOutcome::Fault(SpuFault::DeviceOwnedLine(addr)),
                None => step::execute_instruction(&insn, &mut self.state, self.id, &storage),
            };
            self.push_entry_writes(effects);
            match outcome {
                SpuStepOutcome::Continue => {
                    if ctx.trace_per_step() {
                        self.note_barrier(step_pc, barrier_kind(&insn));
                    }
                    self.pipeline.retire(slot, None);
                    self.state.advance_pc();
                }
                SpuStepOutcome::Branch => self.pipeline.retire(slot, Some(self.state.pc)),
                SpuStepOutcome::Stop { kind, signal } => {
                    self.pipeline.retire(slot, None);
                    self.state.record_stop(kind, signal);
                    self.retire(step_pc, ctx.trace_per_step());
                    self.status = UnitStatus::Finished;
                    break self.step_result(
                        base,
                        YieldReason::Finished,
                        LocalDiagnostics::with_pc(step_pc),
                        None,
                    );
                }
                SpuStepOutcome::Yield {
                    effects: step_effects,
                    reason,
                } => {
                    let trace = ctx.trace_per_step();
                    if trace {
                        let kind = queued_mfc_barrier(&insn, &self.state, &step_effects);
                        self.note_barrier(step_pc, kind);
                    }
                    let atomic = atomic_store_cycles(&insn, &self.state, &step_effects);
                    effects.extend(step_effects);
                    self.finish_yield(&insn, slot, step_pc, trace, reason, atomic);
                    break self.step_result(base, reason, LocalDiagnostics::with_pc(step_pc), None);
                }
                SpuStepOutcome::MemoryRead {
                    ea,
                    lsa,
                    size,
                    acquire_line,
                } => {
                    let completion = step::complete_memory_read(
                        &mut self.state,
                        ctx.memory(),
                        self.id,
                        ea,
                        lsa,
                        size,
                        acquire_line,
                        effects,
                    );
                    let trace = ctx.trace_per_step();
                    if let Some(r) = self.finish_memory_read(completion, slot, step_pc, trace, base)
                    {
                        break r;
                    }
                }
                SpuStepOutcome::Fault(f) => {
                    self.status = UnitStatus::Faulted;
                    let local_diagnostics = match f {
                        SpuFault::LsOutOfRange(addr) | SpuFault::UnwrittenLocalStore(addr) => {
                            LocalDiagnostics::with_pc_ea(step_pc, u64::from(addr))
                        }
                        SpuFault::DeviceOwnedLine(addr) => LocalDiagnostics {
                            faulting_ra: Some(addr),
                            ..LocalDiagnostics::with_pc_ea(step_pc, addr)
                        },
                        SpuFault::RefusedMfcCommand(command) => LocalDiagnostics {
                            mfc_refusal: Some(command),
                            ..LocalDiagnostics::with_pc_ea(step_pc, command.ea)
                        },
                        _ => LocalDiagnostics::with_pc(step_pc),
                    };
                    let fault = guest_fault_for(f);
                    break self.step_result(
                        base,
                        YieldReason::Fault,
                        local_diagnostics,
                        Some(fault),
                    );
                }
            }

            self.retire(step_pc, ctx.trace_per_step());
            debug_assert!(
                self.state.hash_is_current(),
                "state-hash accumulator out of date after retirement at 0x{step_pc:x}"
            );
            remaining = remaining.saturating_sub(1);
            if remaining == 0 {
                break self.step_result(
                    base,
                    YieldReason::BudgetExhausted,
                    LocalDiagnostics::with_pc(step_pc),
                    None,
                );
            }
        };
        // One effect names the step, whatever the number of reads in it.
        if self.state.channels.clock_read {
            effects.push(Effect::ClockRead { source: self.id });
        }
        result
    }

    fn snapshot(&self) -> SpuSnapshot {
        // The pattern names every field, so the compiler rejects a new field until the pattern
        // names it.
        let SpuExecutionUnit {
            // The unit's identity, not its context.
            id: _,
            state,
            status,
            stall,
            pipeline,
            // Trace output the runtime drains, not state.
            barriers: _,
            per_step_hashes: _,
            per_step_full_states: _,
            // Trace instruments: the step the records carry and the
            // window of full records.
            retirement_counter: _,
            full_state_window: _,
        } = self;
        SpuSnapshot {
            state: state.clone(),
            status: *status,
            stall: *stall,
            pipeline: pipeline.clone(),
        }
    }

    /// The storage limit can change after the stop, so the address wraps at
    /// the present limit.
    ///
    /// [CBEA p:95 s:8.5.3] a read of SPU_NPC gives the local storage address of the instruction that a start would run next.
    fn stop_registers(&self) -> Option<StopRegisters> {
        self.state.stop.map(|stop| StopRegisters {
            status: stop.status_word(),
            npc: self.state.insn_addr(stop.npc) | u32::from(stop.interrupts_enabled),
        })
    }

    /// [CBEA p:95 s:8.5.3] a restart resumes at SPU_NPC; [CBEA p:94 s:8.5.2] it clears the C, I, S, H and P bits.
    /// [CBEA p:96 s:8.5.3] `SPU_NPC[IE]` is the interrupt-enable state at start.
    /// [SPU-ISA p:31 s:3] the resume address wraps at the LSLR, as every local-storage address does.
    fn restart(&mut self) -> Result<(), RestartError> {
        let stop = self.state.stop.take().ok_or(RestartError::NotStopped)?;
        // [CBE-Handbook p:695 s:24.3.3.4] a hint stays loaded until another hint or a synchronizing event, a sync or a start, replaces it.
        self.pipeline.clear_hints();
        self.state.pc = self.state.insn_addr(stop.npc);
        self.state.set_interrupts_enabled(stop.interrupts_enabled);
        self.status = UnitStatus::Runnable;
        Ok(())
    }

    /// [CBEA p:94 s:8.5.2] R is set while the SPU runs and clear once it stops.
    /// A unit CellGov refused issues no instructions, so it reports R clear
    /// with no stop cause.
    fn spu_status(&self) -> Option<u32> {
        if self.status == UnitStatus::Faulted {
            return Some(0);
        }
        Some(
            self.state
                .stop
                .map_or(SPU_STATUS_R, |stop| stop.status_word()),
        )
    }

    /// [CBEA p:92 s:8.5.1] a stop request stops instruction issue; [CBEA p:95 s:8.5.3] SPU_NPC then names the next instruction.
    /// A unit CellGov refused keeps its refusal, and a stopped unit its
    /// stop.
    fn request_stop(&mut self, waiting: bool) -> Result<(), ProblemStateError> {
        if self.state.stop.is_none() && self.status != UnitStatus::Faulted {
            self.state
                .record_stop(SpuStopKind::Requested { waiting }, 0);
            self.status = UnitStatus::Finished;
            self.stall = None;
        }
        Ok(())
    }

    /// [CBEA p:95 s:8.5.3] a write updates SPU_NPC only while the SPU is stopped.
    /// [CBEA p:96 s:8.5.3] its least significant bit is the interrupt-enable state at start.
    /// A new SPU_NPC abandons a parked channel access, which took
    /// nothing.
    fn write_npc(&mut self, npc: u32) -> Result<(), ProblemStateError> {
        if self.status == UnitStatus::Faulted {
            return Err(ProblemStateError::Refused);
        }
        let lslr = self.state.lslr();
        let stop = self.state.stop.as_mut().ok_or(ProblemStateError::Running)?;
        stop.npc = npc & lslr & !3;
        stop.interrupts_enabled = npc & 1 != 0;
        Ok(())
    }

    fn write_signal(
        &mut self,
        register: SignalNotifier,
        value: u32,
    ) -> Result<(), ProblemStateError> {
        let index = match register {
            SignalNotifier::One => 0,
            SignalNotifier::Two => 1,
        };
        let signal = &mut self.state.signals[index];
        signal.write(value);
        // A write in OR mode keeps the earlier bits, so it gives no word.
        if signal.mode == SignalNotifyMode::Overwrite {
            let channel = [spu::SPU_RD_SIG_NOTIFY_1, spu::SPU_RD_SIG_NOTIFY_2][index];
            self.state.mark_channel(ChannelPort::Data(channel), true);
        }
        Ok(())
    }

    /// The runtime holds the inbound mailbox, so the unit answers neither
    /// half of its channel.
    ///
    /// [CBEA p:237 s:16.3.2] the data of channel x'0' is the pending event register, without the mask.
    fn read_channel_port(&self, port: ChannelPort) -> Result<Option<u32>, ProblemStateError> {
        let channels = &self.state.channels;
        Ok(match port {
            ChannelPort::Count(spu::SPU_RD_IN_MBOX) => None,
            ChannelPort::Count(channel) => spu_channel_port(channel)
                .and_then(|row| row.empty_count)
                .and_then(|_| exec::channel_count(channel, &self.state)),
            ChannelPort::Data(channel) => match channel {
                spu::SPU_RD_EVENT_STAT => Some(channels.pending_events),
                spu::SPU_WR_EVENT_MASK => Some(channels.event_mask),
                spu::SPU_RD_SIG_NOTIFY_1 => Some(self.state.signals[0].word),
                spu::SPU_RD_SIG_NOTIFY_2 => Some(self.state.signals[1].word),
                spu::MFC_RD_TAG_STAT => Some(channels.tag_status_read.unwrap_or(0)),
                spu::MFC_RD_LIST_STALL_STAT => Some(channels.list_stall_status),
                spu::MFC_RD_ATOMIC_STAT => Some(channels.atomic_status),
                _ => None,
            },
        })
    }

    /// The unit takes a count store only when the value is the count of the
    /// empty channel, and the store then empties the channel.
    ///
    /// The unit holds the status words of `MFC_RdTagStat` and
    /// `MFC_RdListStallStat` only while the channel counts 1, so a count
    /// store drops the word.
    ///
    /// lv1's reset stores the data 0 to `SPU_WrDec`, `SPU_WrSRR0` and
    /// `MFC_WrTagMask`:
    /// - The tag mask keeps its word, because only a channel write changes it.
    /// - No source says what the store does to the other two, and CellGov
    ///   chose the effects. The decrementer keeps its count and its run state,
    ///   because only a channel write loads it. The word replaces SRR0,
    ///   because a reset that stores 0 most likely clears it.
    ///
    /// [CBEA p:125 s:9.3.3] the MFC keeps the tag mask until a later wrch to `MFC_WrTagMask` changes it.
    /// [CBEA p:139 s:9.7.1] the write of `SPU_WrDec` loads the decrementer.
    /// [CBEA p:237 s:16.3.2] a data store does not change the count and causes no channel activity, so it raises no event.
    fn write_channel_port(
        &mut self,
        port: ChannelPort,
        value: u32,
    ) -> Result<bool, ProblemStateError> {
        let state = &mut self.state;
        let sourced = state.has_source(port);
        let channels = &mut state.channels;
        match port {
            ChannelPort::Count(channel) => {
                if spu_channel_port(channel).and_then(|row| row.empty_count) != Some(value) {
                    return Ok(false);
                }
                // [CBEA p:238 s:16.3.3] the register changes only the count, so no source gives the data of a status word that the unit drops.
                let dropped = match channel {
                    spu::MFC_RD_TAG_STAT => channels.tag_status_read.is_some(),
                    spu::MFC_RD_LIST_STALL_STAT => channels.list_stall_status != 0,
                    _ => false,
                };
                match channel {
                    spu::SPU_RD_EVENT_STAT => channels.event_count = false,
                    spu::SPU_RD_SIG_NOTIFY_1 => state.signals[0].pending = false,
                    spu::SPU_RD_SIG_NOTIFY_2 => state.signals[1].pending = false,
                    spu::MFC_WR_MSSYNC_REQ => channels.mssync_tracking = None,
                    // The commands in the queue hold its slots.
                    spu::MFC_CMD => return Ok(channels.cmd_queue_free == value),
                    // The unit takes each update request at once.
                    spu::MFC_WR_TAG_UPDATE => {}
                    // CellGov chose that this store also ends a waiting
                    // update request, so that a new context starts with
                    // none. No source names the store that ends one.
                    // [CBE-Handbook p:366 s:12.5.2.1] [CBE-Handbook p:367 s:12.5.2.1] the steps that prepare an SPE for a new context store the count 0 for MFC_RdTagStat.
                    spu::MFC_RD_TAG_STAT => {
                        channels.tag_status_read = None;
                        channels.tag_update = None;
                    }
                    spu::MFC_RD_LIST_STALL_STAT => channels.list_stall_status = 0,
                    spu::MFC_RD_ATOMIC_STAT => channels.atomic_status_ready = false,
                    spu::SPU_WR_OUT_MBOX => channels.out_mbox = None,
                    spu::SPU_WR_OUT_INTR_MBOX => channels.out_intr_mbox = None,
                    _ => return Ok(false),
                }
                if dropped {
                    state.mark_channel(ChannelPort::Data(channel), false);
                }
                // No source says whether the first store changes the count
                // from 0.
                if channel == spu::MFC_WR_MSSYNC_REQ && !sourced {
                    state.note_possible_events(spu::event::MS);
                }
            }
            ChannelPort::Data(channel) => match channel {
                spu::SPU_RD_EVENT_STAT => state.store_pending_events(value),
                spu::SPU_WR_EVENT_MASK => channels.event_mask = value,
                spu::SPU_RD_SIG_NOTIFY_1 => state.signals[0].word = value,
                spu::SPU_RD_SIG_NOTIFY_2 => state.signals[1].word = value,
                spu::MFC_RD_ATOMIC_STAT => channels.atomic_status = value,
                spu::SPU_WR_DEC | spu::MFC_WR_TAG_MASK => {}
                spu::SPU_WR_SRR0 => state.set_srr0(value),
                // The unit holds these words only while the channel counts 1.
                spu::MFC_RD_TAG_STAT if value == 0 && channels.tag_status_read.is_none() => {}
                spu::MFC_RD_LIST_STALL_STAT if value == 0 && channels.list_stall_status == 0 => {}
                _ => return Ok(false),
            },
        }
        state.mark_channel(port, true);
        Ok(true)
    }

    fn unsourced_channels(&self) -> UnsourcedChannels {
        self.state.unsourced_channels()
    }

    fn mark_channel_port(&mut self, port: ChannelPort, sourced: bool) {
        self.state.mark_channel(port, sourced);
    }

    fn refresh_channels(&mut self, ctx: &ExecutionContext<'_>) {
        step::enter_step(&mut self.state, self.id, ctx);
    }

    fn enter_spu_area(&mut self) {
        self.state.enter_area();
    }

    fn drain_local_store_writes(&mut self) -> Vec<(u32, u32)> {
        self.state.drain_stored_quadwords()
    }

    fn take_mfc_address(&mut self) -> Option<u64> {
        self.state.take_mfc_address()
    }

    fn halt_decrementer(&mut self, halted: bool, now: GuestTicks) {
        self.state.set_clock(now);
        self.state.set_decrementer_halt(halted);
    }

    fn local_storage_limit(&self) -> Option<u32> {
        Some(self.state.lslr())
    }

    /// [SPU-ISA p:31 s:3] the limit must not change while the SPU runs.
    fn set_local_storage_limit(&mut self, limit: u32) -> Result<(), ProblemStateError> {
        if self.status == UnitStatus::Faulted {
            return Err(ProblemStateError::Refused);
        }
        if self.state.stop.is_none() {
            return Err(ProblemStateError::Running);
        }
        self.state.set_lslr(limit);
        Ok(())
    }

    /// [CBEA p:239 s:16.4] SPU_Cfg sets each signal-notification register to overwrite or to OR.
    fn set_signal_logical_or(
        &mut self,
        register: SignalNotifier,
        logical_or: bool,
    ) -> Result<(), ProblemStateError> {
        let index = match register {
            SignalNotifier::One => 0,
            SignalNotifier::Two => 1,
        };
        self.state.signals[index].mode = if logical_or {
            SignalNotifyMode::LogicalOr
        } else {
            SignalNotifyMode::Overwrite
        };
        Ok(())
    }

    /// [CBEA p:98 s:8.6.1] an MMIO read of SPU_Out_Mbox takes the oldest message out of the queue.
    fn read_out_mbox(&mut self) -> Result<Option<u32>, ProblemStateError> {
        Ok(self.state.channels.out_mbox.take())
    }

    fn connect_out_intr_mbox(&mut self) -> Result<(), ProblemStateError> {
        self.state.channels.out_intr_mbox_connected = true;
        Ok(())
    }

    /// [CBEA p:134 s:9.5.2] a read of the SPU Outbound Interrupt Mailbox Register frees the slot a write took.
    fn read_out_intr_mbox(&mut self) -> Result<Option<u32>, ProblemStateError> {
        Ok(self.state.channels.out_intr_mbox.take())
    }

    fn take_out_intr_mbox_interrupt(&mut self) -> bool {
        std::mem::take(&mut self.state.channels.out_intr_mbox_interrupt)
    }

    fn out_mailboxes(&self) -> Option<OutMailboxes> {
        let c = &self.state.channels;
        Some(OutMailboxes {
            out_mbox: c.out_mbox,
            out_intr_mbox: c.out_intr_mbox,
        })
    }

    fn channel_stall(&self) -> Option<ChannelStall> {
        self.stall
    }

    /// The decrementer's zero crossing, for a unit parked where an event
    /// ends its wait.
    fn event_deadline(&self) -> Option<cellgov_time::GuestTicks> {
        self.stall
            .filter(|stall| stall.wake == StallWake::Event)
            .and_then(|_| self.state.decrementer_event_tick())
    }

    fn local_reservation(&self) -> Option<u64> {
        self.state.reservation().map(|line| line.addr())
    }

    fn drain_barriers(&mut self) -> Vec<cellgov_exec::RetiredBarrier> {
        std::mem::take(&mut self.barriers)
    }

    fn drain_retired_spu_state_hashes(&mut self) -> Vec<(u64, u64, u64)> {
        std::mem::take(&mut self.per_step_hashes)
    }

    fn drain_retired_spu_state_full(&mut self) -> Vec<(u64, u64, cellgov_exec::SpuFingerprint)> {
        std::mem::take(&mut self.per_step_full_states)
    }

    /// [CBEA p:60 s:7.5] a get moves main-storage bytes into local storage.
    ///
    /// Each byte's address wraps by the limit register, so a landing never
    /// escapes local store.
    fn land_local_store(&mut self, lsa: u32, bytes: &[u8]) -> Result<(), ProblemStateError> {
        self.state.write_ls_wrapped(lsa, bytes);
        Ok(())
    }

    /// Each byte's address wraps by the limit register, as for a landing.
    fn read_local_store(&self, lsa: u32, len: u32) -> Result<Vec<u8>, ProblemStateError> {
        Ok(self.state.read_ls_wrapped(lsa, len))
    }

    fn local_memory_hash(&self) -> Option<u64> {
        Some(super::spu_unit::local_memory_hash(&self.state))
    }

    fn start_held_lists(&mut self, view: cellgov_exec::MfcOrderingView) -> Vec<Effect> {
        exec::start_held_lists(&mut self.state, self.id, view)
    }

    fn holds_list(&self) -> bool {
        !self.state.channels.lists.is_empty()
    }
}

/// The barrier `insn` is, if it is one.
fn barrier_kind(insn: &crate::instruction::SpuInstruction) -> Option<BarrierKind> {
    use crate::instruction::SpuInstruction;
    match insn {
        SpuInstruction::Sync { c: false } => Some(BarrierKind::SpuSync),
        SpuInstruction::Sync { c: true } => Some(BarrierKind::SpuSyncC),
        SpuInstruction::Dsync => Some(BarrierKind::SpuDsync),
        _ => None,
    }
}

/// The barrier an `MFC_Cmd` write queued, if its command orders the
/// queue. A write whose first effect is an invalid command orders
/// nothing.
fn queued_mfc_barrier(
    insn: &crate::instruction::SpuInstruction,
    state: &crate::state::SpuState,
    effects: &[Effect],
) -> Option<BarrierKind> {
    let crate::instruction::SpuInstruction::Wrch {
        channel: spu::MFC_CMD,
        rt,
    } = *insn
    else {
        return None;
    };
    if !matches!(effects.first(), Some(Effect::DmaEnqueue { .. })) {
        return None;
    }
    exec::mfc_barrier_kind(state.reg_word(rt))
}

/// The cycles an instruction that yielded takes as an atomic store: a
/// putllc that kept its reservation or a putlluc, and 0 for anything
/// else, a store the MFC refused among them.
fn atomic_store_cycles(
    insn: &crate::instruction::SpuInstruction,
    state: &crate::state::SpuState,
    effects: &[Effect],
) -> u64 {
    let crate::instruction::SpuInstruction::Wrch {
        channel: spu::MFC_CMD,
        rt,
    } = *insn
    else {
        return 0;
    };
    if effects
        .iter()
        .any(|e| matches!(e, Effect::MfcInvalidCommand { .. }))
    {
        return 0;
    }
    match spu::MfcCmd::new(state.reg_word(rt)).opcode() {
        spu::MFC_PUTLLC => SPU_PUTLLC_CYCLES,
        spu::MFC_PUTLLUC => SPU_PUTLLUC_CYCLES,
        _ => 0,
    }
}

/// The channel a stalled instruction names and the event that ends the
/// stall, or `None` for an instruction with no blocking channel.
fn channel_stall(insn: &crate::instruction::SpuInstruction) -> Option<ChannelStall> {
    use crate::instruction::SpuInstruction;
    let channel = match insn {
        SpuInstruction::Rdch { channel, .. } | SpuInstruction::Wrch { channel, .. } => *channel,
        _ => return None,
    };
    let wake = match channel {
        spu::SPU_RD_IN_MBOX => StallWake::MailboxDelivery,
        spu::MFC_RD_TAG_STAT | spu::MFC_RD_LIST_STALL_STAT => StallWake::DmaCompletion,
        spu::SPU_WR_OUT_MBOX | spu::SPU_WR_OUT_INTR_MBOX => StallWake::OutboundMailboxRead,
        spu::MFC_CMD => StallWake::CommandQueueSlot,
        spu::SPU_RD_SIG_NOTIFY_1 => StallWake::SignalWrite(SignalNotifier::One),
        spu::SPU_RD_SIG_NOTIFY_2 => StallWake::SignalWrite(SignalNotifier::Two),
        spu::MFC_RD_ATOMIC_STAT => StallWake::AtomicCommandCompletion,
        spu::MFC_WR_MSSYNC_REQ => StallWake::MultisourceSync,
        spu::SPU_RD_EVENT_STAT => StallWake::Event,
        _ => return None,
    };
    Some(ChannelStall { channel, wake })
}

//! The syscall entry: classify a yield, dispatch the request, deliver the return, and drain invariant breaks.

use cellgov_diag::Outcome;
use cellgov_event::UnitId;
use cellgov_exec::ExecutionStepResult;
use cellgov_lv2::{Lv2Answer, Lv2Dispatch, PendingResponse};
use cellgov_trace::{TraceRecord, TracedSyscallDisposition};

use crate::runtime::calls::EnteredCall;
use crate::runtime::types::RuntimeMode;
use crate::runtime::{
    trace_bridge::{traced_invariant_break_reason, MemoryView},
    HostInvariantBreak, Runtime,
};

use super::checks::{disposition_from_request, writes_output_in_order};

impl Runtime {
    /// Map the RSX context window at `base` in `source`'s space: the
    /// DMA control block with the host's window access mode, then the
    /// driver-info and reports blocks read-write. It maps each block
    /// only as far as the console backs it: see
    /// `region::DRIVER_INFO_BACKED_SIZE` and `region::REPORTS_BACKED_SIZE`.
    /// The control block and the reports block are caching-inhibited:
    /// see `region::CONTROL_SIZE` and `region::REPORTS_OFFSET`.
    fn install_rsx_window(&mut self, source: UnitId, base: u32) {
        use cellgov_ps3_abi::lv2::rsx::region;
        let access = self.rsx_window_access;
        let caller_space = self.spaces.space_of(source);
        let mem = crate::runtime::spaces::resolve_space_memory_for_write(
            &mut self.memory,
            &mut self.spaces,
            caller_space,
        );
        let installed = mem
            .install_caching_inhibited_region_with_access(
                u64::from(base),
                region::CONTROL_SIZE as usize,
                crate::rsx::CONTROL_REGION,
                cellgov_mem::PageSize::Page64K,
                access,
            )
            .and_then(|()| {
                mem.install_region(
                    u64::from(base + region::DRIVER_INFO_OFFSET),
                    region::DRIVER_INFO_BACKED_SIZE as usize,
                    crate::rsx::CONTEXT_REGION,
                    cellgov_mem::PageSize::Page4K,
                )
            })
            .and_then(|()| {
                mem.install_caching_inhibited_region(
                    u64::from(base + region::REPORTS_OFFSET),
                    region::REPORTS_BACKED_SIZE as usize,
                    crate::rsx::REPORTS_REGION,
                    cellgov_mem::PageSize::Page64K,
                )
            });
        if let Err(err) = installed {
            self.lv2_host.log_invariant_break(
                "dispatch.rsx_window_install_overlap",
                format_args!(
                    "RSX context window at 0x{base:08x}+0x{:x} overlaps the caller's \
                     existing layout in space {}: {err}; the window is not fully mapped",
                    region::CONTEXT_RESERVATION,
                    caller_space.raw(),
                ),
            );
        }
    }

    /// Drops the reservation `unit` holds, as a store conditional in the
    /// kernel or in lv1 does.
    ///
    /// LV2 drops the reservation of the caller on every system call. In the
    /// `ppu_reservation_lv2` console capture, a `stwcx.` fails after each
    /// of these calls:
    ///
    /// - a call that writes outside the reserved granule;
    /// - a call that writes into the reserved granule;
    /// - a yield to another runnable thread.
    ///
    /// The unit clears its local register when it next runs and finds
    /// no table entry.
    pub(in crate::runtime) fn drop_reservation(&mut self, unit: UnitId) {
        let space = self.spaces.space_of(unit);
        let (_, reservations) = crate::runtime::spaces::resolve_commit_targets(
            &mut self.memory,
            &mut self.reservations,
            &mut self.spaces,
            space,
        );
        reservations.remove_if_present(unit);
    }

    pub(in crate::runtime) fn dispatch_syscall(
        &mut self,
        result: &ExecutionStepResult,
        source: UnitId,
    ) {
        let Some(raw_args) = &result.syscall_args else {
            return;
        };
        // Synthetic / fake-ISA callers do not populate LEV.
        let lev = result.local_diagnostics.syscall_lev.unwrap_or(0);
        // [PPC-Book3 p:12 s:2.3.1] LEV = 1 invokes the hypervisor, and LV2 receives no request.
        debug_assert_ne!(lev, 1, "the commit hands a hypercall to the hypervisor");
        let num = raw_args[0];
        let args8: [u64; 8] = [
            raw_args[1],
            raw_args[2],
            raw_args[3],
            raw_args[4],
            raw_args[5],
            raw_args[6],
            raw_args[7],
            raw_args[8],
        ];

        use cellgov_ps3_abi::lv2::syscall::{TIMER_SLEEP, TIMER_USLEEP};
        let is_timer_fast_path = lev == 0 && cellgov_lv2::request::RUNTIME_FAST_PATH.contains(&num);

        // Classify upfront so the entry record can carry the
        // disposition byte. Timer fast-path skips classify (the
        // disposition is known by shape and the path bypasses
        // `Lv2Host::dispatch` entirely).
        let (disposition, request) = if is_timer_fast_path {
            (TracedSyscallDisposition::TimerFastPath, None)
        } else {
            let req = cellgov_lv2::request::classify_with_lev(lev, num, &args8);
            let d = if lev != 0 {
                TracedSyscallDisposition::Hypercall
            } else {
                disposition_from_request(&req)
            };
            (d, Some(req))
        };

        // Emit the entry record before any state mutation.
        let pc = result.local_diagnostics.pc;
        let entered = self.enter_system_call(source, num, args8, pc, disposition);
        self.drop_reservation(source);

        if let Some(request) = request {
            if matches!(request, cellgov_lv2::request::Lv2Request::PpuThreadYield) {
                self.ppe_placement.note_yield(source);
            }
            let ordinal = (lev == 0).then_some(num);
            self.dispatch_lv2_request_inner(request, source, ordinal, Some(entered));
            return;
        }
        self.note_system_call(entered, Outcome::Handled);

        // Timer path: park the caller until guest time reaches the
        // requested interval, still bypassing `Lv2Host::dispatch`.
        // Other threads run meanwhile; when everything is parked, the
        // all-blocked time-warp jumps the clock to the deadline. The
        // lv2_timer_time_tty capture reads CELL_OK after at least the
        // interval for both calls, and a return within 80 timebase
        // ticks for a zero interval.
        let usec = match num {
            TIMER_USLEEP => args8[0],
            // The seconds-granularity call takes an unsigned 32-bit
            // second count, so only the low word of the argument
            // register carries a value. u32::MAX seconds fits in u64
            // microseconds, so the scale cannot overflow.
            TIMER_SLEEP => u64::from(args8[0] as u32) * 1_000_000,
            _ => unreachable!("is_timer_fast_path implies num is TIMER_USLEEP or TIMER_SLEEP"),
        };
        self.timer_sleep_dispatches = self.timer_sleep_dispatches.saturating_add(1);
        if usec == 0 {
            // Zero-interval sleep is a yield, not a park.
            self.deliver_syscall_return(source, 0);
            return;
        }
        let deadline = self.deadline_after_usec(usec);
        self.park_pending(
            source,
            PendingResponse::ReturnCode { code: 0 },
            "runtime.dispatch_syscall_timer_park_pending_response_displaced",
            "parked on a timer sleep",
            "timer park",
        );
        self.arm_timer_wake(
            deadline,
            source,
            crate::timer_queue::TimerWakeKind::Sleep,
            "runtime.dispatch_syscall_timer_park_timer_wake_displaced",
            "parked on a timer sleep",
        );
    }

    /// Store a syscall's return value for `unit`'s next step and trace
    /// it. Every path that resolves a syscall -- immediate, wake, timer
    /// -- delivers through here, so the stream carries one
    /// `SyscallReturned` per value the guest sees in `r3`.
    pub(in crate::runtime) fn deliver_syscall_return(&mut self, unit: UnitId, code: u64) {
        if self.mode != RuntimeMode::FaultDriven {
            self.trace.record(&TraceRecord::SyscallReturned {
                unit,
                code,
                time: self.time,
            });
        }
        self.note_system_call_return(unit, code);
        self.registry.set_syscall_return(unit, code);
    }

    /// Drain buffered LV2 invariant breaks at the boundary that
    /// produced them, into the observations of the step. Always drains
    /// so the buffer stays bounded; only emits trace records under modes
    /// that write a trace stream. Called after every host dispatch and
    /// after timer-wake firing, so a break logged during expiry is not
    /// attributed to the next syscall's dispatch boundary.
    pub(in crate::runtime) fn drain_invariant_breaks_to_trace(&mut self) {
        self.drain_invariant_breaks_of(None, None);
    }

    /// The drain of [`Self::drain_invariant_breaks_to_trace`] in the work for
    /// `unit`. The host logged the breaks from the index `answer` on while it
    /// answered a system call of `unit`.
    pub(in crate::runtime) fn drain_invariant_breaks_of(
        &mut self,
        unit: Option<UnitId>,
        answer: Option<usize>,
    ) {
        let traces = self.mode != RuntimeMode::FaultDriven;
        let pending = self.lv2_host.drain_pending_invariant_breaks();
        for (index, broken) in pending.enumerate() {
            if traces {
                self.trace.record(&TraceRecord::HostInvariantBreak {
                    reason: traced_invariant_break_reason(broken.reason),
                });
            }
            if broken.is_reported {
                continue;
            }
            self.observations.invariant_breaks.push(HostInvariantBreak {
                unit,
                in_answer: answer.is_some_and(|first| index >= first),
                broken,
            });
        }
    }

    #[cfg(test)]
    pub(crate) fn dispatch_lv2_request(
        &mut self,
        request: cellgov_lv2::Lv2Request,
        source: UnitId,
    ) {
        self.dispatch_lv2_request_inner(request, source, None, None);
    }

    /// Dispatches `request`, which the call `entered` makes. A test can give a
    /// request with no call.
    fn dispatch_lv2_request_inner(
        &mut self,
        request: cellgov_lv2::Lv2Request,
        source: UnitId,
        ordinal: Option<u64>,
        entered: Option<EnteredCall>,
    ) {
        // Both exit forms terminate the calling process, and an
        // exit-and-spawn whose argv walk finds no target is just an
        // exit. A ProcessExit2 that resolves to Immediate(0) must
        // therefore trigger the same finish-all sweep as a plain exit,
        // or the guest resumes past a noreturn call. Child
        // exits arrive as Lv2Dispatch::ProcessExitChild and never
        // reach the Immediate arm, so the flag stays boot-only there.
        let is_process_exit = matches!(
            request,
            cellgov_lv2::Lv2Request::ProcessExit { .. }
                | cellgov_lv2::Lv2Request::ProcessExit2 { .. }
        );
        let wait_timeout_usec = request.wait_timeout_usec();
        let output_in_order = writes_output_in_order(&request);
        let memory = MemoryView {
            memory: crate::runtime::spaces::resolve_unit_memory(&self.memory, &self.spaces, source),
            registry: &self.registry,
            current_tick: self.time,
        };
        let logged_before = self.lv2_host.pending_invariant_breaks().len();
        let Lv2Answer { dispatch, outcome } =
            self.lv2_host.answer(request, source, &memory, ordinal);
        if let Some(entered) = entered {
            self.note_system_call(entered, outcome);
        }
        self.drain_invariant_breaks_of(Some(source), Some(logged_before));
        self.install_pending_shm_regions(source);
        self.install_pending_large_page_areas(source);
        // A 670 maps its context window in the caller's space before the
        // init fills and out-pointer writes it emitted commit.
        if let Some(base) = self.lv2_host.take_pending_window_install() {
            self.install_rsx_window(source, base);
        }
        self.remove_pending_shm_windows(source);
        match dispatch {
            Lv2Dispatch::Immediate { code, effects } if output_in_order => {
                self.handle_immediate_in_order(source, code, effects);
            }
            Lv2Dispatch::Immediate { code, effects } => {
                if is_process_exit {
                    self.step_woke_others = true;
                }
                self.handle_immediate(source, code, effects, is_process_exit);
            }
            Lv2Dispatch::ImmediateRegisters {
                code,
                effects,
                registers,
            } => {
                self.handle_immediate(source, code, effects, false);
                for (reg, value) in registers {
                    self.registry.push_register_write(source, reg, value);
                }
            }
            Lv2Dispatch::RegisterSpu {
                inits,
                effects,
                code,
            } => {
                self.handle_register_spu(source, inits, effects, code);
            }
            Lv2Dispatch::Block {
                reason,
                pending,
                effects,
            } => {
                self.handle_block(source, pending, effects);
                self.register_wait_deadline(source, reason, wait_timeout_usec);
            }
            Lv2Dispatch::PpuThreadExit {
                exit_value,
                woken_unit_ids,
                lwmutex_inheritors,
                effects,
            } => {
                if !woken_unit_ids.is_empty() || !lwmutex_inheritors.is_empty() {
                    self.step_woke_others = true;
                }
                self.handle_ppu_thread_exit(
                    source,
                    exit_value,
                    woken_unit_ids,
                    lwmutex_inheritors,
                    effects,
                );
            }
            Lv2Dispatch::PpuThreadCreate { .. } => {
                // The new thread waits for its start, so a create wakes
                // no unit.
                self.handle_ppu_thread_create(source, dispatch);
            }
            Lv2Dispatch::PpuThreadStart { unit } => {
                self.step_woke_others = true;
                self.handle_ppu_thread_start(source, unit);
            }
            Lv2Dispatch::ProcessSpawn { .. } => {
                self.handle_process_spawn(source, dispatch);
            }
            Lv2Dispatch::SpuGroupTerminate {
                group_id,
                finished_units,
            } => {
                self.step_woke_others = true;
                self.handle_spu_group_terminate(source, group_id, finished_units);
            }
            Lv2Dispatch::SpuGroupSuspension { units, suspended } => {
                // A resume makes units runnable again.
                self.step_woke_others = !suspended;
                self.handle_spu_group_suspension(source, units, suspended);
            }
            Lv2Dispatch::RawSpuCreate { id, effects } => {
                self.handle_raw_spu_create(source, id, effects);
            }
            Lv2Dispatch::RawSpuDestroy { id, unit } => {
                self.handle_raw_spu_destroy(source, id, unit);
            }
            Lv2Dispatch::RawSpuReadPuintMb {
                id,
                unit,
                value_ptr,
            } => {
                self.handle_raw_spu_read_puint_mb(source, id, unit, value_ptr);
            }
            Lv2Dispatch::ProcessExitChild { pid, code, effects } => {
                self.handle_process_exit_child(source, pid, code, effects);
            }
            Lv2Dispatch::WakeAndReturn {
                code,
                woken_unit_ids,
                response_updates,
                effects,
            } => {
                if !woken_unit_ids.is_empty() {
                    self.step_woke_others = true;
                }
                self.handle_wake_and_return(
                    source,
                    code,
                    woken_unit_ids,
                    response_updates,
                    effects,
                );
            }
            Lv2Dispatch::BlockAndWake {
                reason,
                pending,
                woken_unit_ids,
                response_updates,
                effects,
            } => {
                if !woken_unit_ids.is_empty() {
                    self.step_woke_others = true;
                }
                self.handle_block_and_wake(
                    source,
                    pending,
                    woken_unit_ids,
                    response_updates,
                    effects,
                );
                self.register_wait_deadline(source, reason, wait_timeout_usec);
            }
        }
    }
}

impl Runtime {
    /// Install the shared-memory regions the dispatch queued, before the
    /// dispatch's effects commit: a 334 that mints a fresh region and an
    /// effect targeting that region in the same dispatch would otherwise
    /// hit `CommitError::OutOfRange` at pre-validation. The installs
    /// collect into a local first, so the borrow on `self.lv2_host`
    /// releases before the loop touches `self.memory`.
    ///
    /// The mapping appears in the CALLER's address space. The syscall
    /// takes no process argument, so the caller's space is the only one
    /// it can name. The handler validated the window against the
    /// caller's view, and the caller's own loads/stores resolve through
    /// that space.
    fn install_pending_shm_regions(&mut self, source: UnitId) {
        let region_installs: Vec<(u64, usize, Option<u64>, u32)> =
            self.lv2_host.drain_pending_region_installs().collect();
        if region_installs.is_empty() {
            return;
        }
        let caller_space = self.spaces.space_of(source);
        for (addr, size, ipc_key, mem_id) in region_installs {
            let mem = crate::runtime::spaces::resolve_space_memory_for_write(
                &mut self.memory,
                &mut self.spaces,
                caller_space,
            );
            if let Err(err) = mem.install_region(addr, size, "shm", cellgov_mem::PageSize::Page64K)
            {
                // Guest-reachable, but no longer expected: sc 334
                // now refuses an occupied window with CELL_EBUSY
                // up front, consulting both the host window table and
                // the caller's committed layout, and sc 337's
                // search skips both. Reaching this arm means a
                // window passed those gates and still failed to
                // install, so the break names a gap between the
                // gates and the caller's real layout. The window
                // stays unmapped, so the caller's next access to
                // it faults instead of aliasing.
                self.lv2_host.log_invariant_break(
                    "dispatch.mmapper_region_install_overlap",
                    format_args!(
                        "shm region install at 0x{addr:08x}+0x{size:x} overlaps the \
                         caller's existing layout in space {}: {err}; window not \
                         installed, the guest already observed success where the \
                         kernel would return CELL_EBUSY",
                        caller_space.raw(),
                    ),
                );
                continue;
            }
            restore_segment_contents(&mut self.lv2_host, mem, mem_id, addr, size);
            // The window now holds the segment's bytes, or zeros.
            self.drop_predecoded_code(addr, size as u64);
            // A keyed window is a view of a process-shared
            // segment; record it so views stay coherent across
            // address spaces once a second space attaches.
            if let Some(key) = ipc_key {
                self.attach_keyed_shm_view(key, size as u64, caller_space, addr);
            }
        }
    }

    /// Install the 1 MiB-page areas the dispatch queued. An area appears
    /// in the caller's space, where its process's blocks are read and
    /// written.
    fn install_pending_large_page_areas(&mut self, source: UnitId) {
        let area_installs: Vec<(u64, usize)> =
            self.lv2_host.drain_pending_area_installs().collect();
        if area_installs.is_empty() {
            return;
        }
        let caller_space = self.spaces.space_of(source);
        for (addr, size) in area_installs {
            let mem = crate::runtime::spaces::resolve_space_memory_for_write(
                &mut self.memory,
                &mut self.spaces,
                caller_space,
            );
            if let Err(err) =
                mem.install_region(addr, size, "large_pages", cellgov_mem::PageSize::Page1M)
            {
                self.lv2_host.log_invariant_break(
                    "dispatch.large_page_area_install_overlap",
                    format_args!(
                        "1 MiB-page area at 0x{addr:08x}+0x{size:x} overlaps the caller's \
                         existing layout in space {}: {err}; area not installed, the \
                         guest already holds a block in it",
                        caller_space.raw(),
                    ),
                );
            }
        }
    }

    /// Remove the shared-memory windows the dispatch queued. A 335 takes
    /// its window out of the caller's space, which is where its 334 / 337
    /// put it.
    fn remove_pending_shm_windows(&mut self, source: UnitId) {
        let region_removals: Vec<(u64, usize, Option<u64>, Option<u32>)> =
            self.lv2_host.drain_pending_region_removals().collect();
        if region_removals.is_empty() {
            return;
        }
        let caller_space = self.spaces.space_of(source);
        self.remove_shm_windows(caller_space, region_removals);
    }

    /// Take each shared-memory window `(addr, size, ipc_key, mem_id)` out
    /// of `space`: its bytes stay with the segment for its next map, its
    /// region leaves the space, and a keyed window's view leaves the
    /// shared-mapping bookkeeping. A 335 drains here, and so does the
    /// exit of a child process that held windows.
    pub(in crate::runtime) fn remove_shm_windows(
        &mut self,
        space: crate::runtime::spaces::AddressSpaceId,
        windows: Vec<(u64, usize, Option<u64>, Option<u32>)>,
    ) {
        for (addr, size, ipc_key, mem_id) in windows {
            let mem = crate::runtime::spaces::resolve_space_memory_for_write(
                &mut self.memory,
                &mut self.spaces,
                space,
            );
            // The segment keeps the window's bytes for its next map.
            let held = cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(addr), size as u64)
                .and_then(|range| mem.read(range))
                .map(std::borrow::Cow::into_owned);
            let removed = mem.remove_region(addr, size);
            if let Err(err) = &removed {
                // The window's install was refused, the one path
                // that leaves a host window with no region; the
                // install arm logged that break already.
                self.lv2_host.log_invariant_break(
                    "dispatch.mmapper_region_remove_missing",
                    format_args!(
                        "shm region removal at 0x{addr:08x}+0x{size:x} in space {}: \
                             {err}; nothing removed",
                        space.raw(),
                    ),
                );
            }
            // With no window removed, `held` came from the regions that
            // tile the range, and those bytes are no part of the segment.
            if let (Ok(_), Some(bytes), Some(mem_id)) = (removed, held, mem_id) {
                self.lv2_host.park_segment_contents(mem_id, bytes);
            }
            // A fetch from the unmapped window must fault, so no decode
            // of its old bytes may survive.
            self.drop_predecoded_code(addr, size as u64);
            if let Some(key) = ipc_key {
                self.detach_keyed_shm_view(key, space, addr);
            }
        }
    }
}

/// Write back into a freshly installed window at `addr` what segment
/// `mem_id` held when the guest last unmapped one of its windows. A segment with no
/// parked contents leaves the window as installed.
fn restore_segment_contents(
    lv2_host: &mut cellgov_lv2::Lv2Host,
    mem: &mut cellgov_mem::GuestMemory,
    mem_id: u32,
    addr: u64,
    size: usize,
) {
    let Some(bytes) = lv2_host.take_segment_contents(mem_id) else {
        return;
    };
    let restored =
        cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(addr), bytes.len() as u64)
            .ok_or(cellgov_mem::MemError::LengthMismatch)
            .and_then(|range| mem.apply_commit(range, &bytes));
    if let Err(err) = restored {
        lv2_host.log_invariant_break(
            "dispatch.mmapper_contents_restore",
            format_args!(
                "shm contents of mem_id {mem_id:#x} not restored at \
                 0x{addr:08x}+0x{size:x}: {err}",
            ),
        );
    }
}

//! PPU thread lifecycle dispatch (create, exit, join).

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::{Lv2Dispatch, PendingResponse};
use crate::host::guest_struct::GuestStruct;
use crate::host::{Lv2Host, Lv2Runtime};
use crate::ppu_thread::{AddJoinWaiter, PpuThreadId};
use cellgov_time::GuestTicks;

impl Lv2Host {
    /// Join a PPU thread and write its exit value to `status_out_ptr`.
    /// The caller waits on a live target until the target exits.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` if the target has no table entry or a live target's caller has no entry.
    /// - `CELL_EFAULT` if the target has exited and the status pointer is null. The join consumes the exit value.
    /// - `CELL_EDEADLK` on a self-join.
    /// - `CELL_EINVAL` immediately if the target is not joinable.
    ///
    /// Facts: `lv2.ppu_thread.join_refuses_nonjoinable`, `lv2.ppu_thread.join_fault_reaps`.
    pub(super) fn dispatch_ppu_thread_join(
        &mut self,
        target: u64,
        status_out_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let target_id = PpuThreadId::new(target);
        let Some(target_thread) = self.state.ppu_threads.get(target_id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if target_thread.state.is_finished() {
            let exit_value = target_thread.exit_value.unwrap_or(0);
            self.state.ppu_threads.reap(target_id);
            if status_out_ptr == 0 {
                return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
            }
            let write = Effect::shared_write(
                ByteRange::contiguous_u32(status_out_ptr, 8),
                WritePayload::from_slice(&exit_value.to_be_bytes()),
                requester,
                tick,
            );
            return Lv2Dispatch::Immediate {
                code: 0,
                effects: vec![write],
            };
        }
        let Some(caller_thread_id) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        match self
            .state
            .ppu_threads
            .add_join_waiter(target_id, caller_thread_id)
        {
            AddJoinWaiter::Parked => Lv2Dispatch::Block {
                reason: crate::dispatch::Lv2BlockReason::PpuThreadJoin { target },
                pending: PendingResponse::PpuThreadJoin {
                    target,
                    status_out_ptr,
                },
                effects: vec![],
            },
            AddJoinWaiter::SelfJoin => Lv2Dispatch::immediate(errno::CELL_EDEADLK.into()),
            AddJoinWaiter::TargetNotJoinable => Lv2Dispatch::immediate(errno::CELL_EINVAL.into()),
            AddJoinWaiter::UnknownTarget | AddJoinWaiter::TargetAlreadyFinished => {
                self.record_invariant_break(
                    "ppu_thread_join.add_join_waiter_unreachable",
                    format_args!(
                        "add_join_waiter returned an outcome the upstream checks ruled out \
                         for target {target_id:?}"
                    ),
                );
                Lv2Dispatch::immediate(errno::CELL_ESRCH.into())
            }
        }
    }

    /// Create a PPU thread with a stack block in the creator's address space.
    /// The runtime installs the stack region and registers the unit through the PPU factory.
    /// The stack uses the lowest free range and has a minimum size of 16 KiB.
    /// A non-joinable thread's exit releases its entry and stack.
    ///
    /// # Errors
    ///
    /// The checks run in this order:
    ///
    /// - `CELL_EFAULT` for a null `id_ptr`, an unreadable parameter block or a null entry descriptor
    ///   pointer.
    /// - `CELL_EINVAL` if a process without debug or root privilege requests a priority outside
    ///   the range of `sys_ppu_thread_set_priority`.
    /// - `CELL_EFAULT` if the entry descriptor is unreadable.
    /// - `CELL_ENOMEM` if the stack fits in no free range of the stack arena.
    ///
    /// Facts: `lv2.ppu_thread.joined_stack_reuse`, `lv2.ppu_thread.create_param_check_order`, `lv2.ppu_thread.create_privileged_priority`.
    #[allow(
        clippy::too_many_arguments,
        reason = "the Lv2Request fields the arm reads, plus the caller"
    )]
    pub(super) fn dispatch_ppu_thread_create(
        &mut self,
        id_ptr: u32,
        param_ptr: u32,
        arg: u64,
        priority: u32,
        stacksize: u64,
        joinable: bool,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        use cellgov_ps3_abi::format::elf::function_descriptor;
        use cellgov_ps3_abi::lv2::ppu_thread::thread_param;
        if let Some(refusal) = self.efault_if_null(&[id_ptr]) {
            return refusal;
        }
        let Some(param) = GuestStruct::read(rt, param_ptr as u64, thread_param::SIZE as usize)
        else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let entry_opd_ptr = param.u32_at(thread_param::ENTRY_OFFSET);
        let param_tls = param.u32_at(thread_param::TLS_OFFSET);

        if entry_opd_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }

        // `sys_ppu_thread_set_priority` (47) enforces the same window.
        use cellgov_ps3_abi::lv2::ppu_thread::{PPU_THREAD_PRIORITY_MAX, PPU_THREAD_PRIORITY_MIN};
        let prio = priority as i32;
        if !self.privilege_of(requester).debug_or_root()
            && !(PPU_THREAD_PRIORITY_MIN..=PPU_THREAD_PRIORITY_MAX).contains(&prio)
        {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }

        let Some(opd) = GuestStruct::read(rt, entry_opd_ptr as u64, function_descriptor::SIZE)
        else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let entry_code = u64::from(opd.u32_at(function_descriptor::CODE_OFFSET));
        let entry_toc = u64::from(opd.u32_at(function_descriptor::TOC_OFFSET));

        // The minimum stack size covers the ABI back-chain and register save area.
        let size = stacksize.max(0x4000);
        let stack = match self.allocate_child_stack(size, 0x10) {
            Some(s) => s,
            None => {
                return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
            }
        };

        Lv2Dispatch::PpuThreadCreate {
            id_ptr,
            init: crate::dispatch::PpuThreadInitState {
                entry_code,
                entry_toc,
                arg,
                extra_args: [0; 7],
                stack_top: stack.initial_sp(),
                // The caller supplies an initialized TLS block. The dispatch copies its base to
                // r13 without validation.
                tls_base: param_tls as u64,
                // If the thread returns through the zero link register, it traps.
                lr_sentinel: 0,
            },
            stack_base: stack.base,
            stack_size: stack.size,
            priority,
            joinable,
            effects: vec![],
        }
    }

    /// Finish the calling PPU thread and return its joiner wakeups.
    /// See [`Self::release_held_lwmutexes_on_exit`] for lwmutex transfers.
    pub(super) fn dispatch_ppu_thread_exit(
        &mut self,
        exit_value: u64,
        requester: UnitId,
    ) -> Lv2Dispatch {
        // An abnormal exit can skip the user-space unlock wrapper.
        if let Some(tid) = self.state.ppu_threads.thread_id_for_unit(requester) {
            self.lwmutex_holds_clear(tid);
        }
        let waiters_unit_ids = match self.state.ppu_threads.thread_id_for_unit(requester) {
            Some(tid) => {
                let waiter_thread_ids = self.state.ppu_threads.mark_finished(tid, exit_value);
                waiter_thread_ids
                    .into_iter()
                    .filter_map(|wtid| self.resolve_wake_thread(wtid, "ppu_thread_exit.joiner"))
                    .collect()
            }
            None => {
                // Test fixtures can leave the table empty. A missing caller in a populated table
                // can strand joiners.
                if !self.state.ppu_threads.is_empty() {
                    self.record_invariant_break(
                        "ppu_thread_exit.unknown_caller",
                        format_args!(
                            "sys_ppu_thread_exit from UnitId {requester:?} not in \
                             PpuThreadTable (table non-empty); joiners (if any) will \
                             not wake"
                        ),
                    );
                }
                Vec::new()
            }
        };
        let lwmutex_inheritors = self.release_held_lwmutexes_on_exit();
        if !lwmutex_inheritors.is_empty() {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the lightweight mutexes of a thread that exits",
            ));
        }
        Lv2Dispatch::PpuThreadExit {
            exit_value,
            woken_unit_ids: waiters_unit_ids,
            lwmutex_inheritors,
            effects: vec![],
        }
    }

    /// Transfers one sleeper from each nonempty kernel lwmutex sleep queue.
    /// Each woken thread updates the user-space lock record through `LwMutexWake`.
    fn release_held_lwmutexes_on_exit(&mut self) -> Vec<UnitId> {
        let ids: Vec<u32> = self
            .state
            .lwmutexes
            .iter_ids()
            .filter(|id| {
                self.state
                    .lwmutexes
                    .lookup(*id)
                    .map(|e| !e.waiters().is_empty())
                    .unwrap_or(false)
            })
            .collect();
        let mut inheritors = Vec::new();
        for id in ids {
            if let crate::sync_primitives::LwMutexRelease::Transferred { new_owner } = self
                .state
                .lwmutexes
                .release_and_wake_next(id, PpuThreadId::PRIMARY)
            {
                if let Some(unit) =
                    self.resolve_wake_thread(new_owner, "ppu_thread_exit.lwmutex_transfer")
                {
                    inheritors.push(unit);
                }
            }
        }
        inheritors
    }
}

#[cfg(test)]
#[path = "tests/ppu_thread_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ppu_thread_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/ppu_thread_start_console_tests.rs"]
mod start_console_tests;

#[cfg(test)]
#[path = "tests/ppu_thread_joinable_console_tests.rs"]
mod joinable_console_tests;

//! Handles typed syscall requests and fallback cases for [`Lv2Host::dispatch`](crate::host::Lv2Host::dispatch).

use cellgov_diag::{CallNumber, Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::ppu_thread::{
    SYS_PPU_THREAD_CREATE_INTERRUPT, SYS_PPU_THREAD_CREATE_JOINABLE,
};

use crate::dispatch::Lv2Dispatch;

use crate::host::{Lv2Host, Lv2Runtime};
use cellgov_ps3_abi::lv2::{errno, syscall};
use cellgov_time::GuestTicks;

/// The gap of system call `number`, which no arm answers.
pub(super) fn system_call_gap(number: u64) -> Gap {
    let row = syscall::lookup(number);
    let name = row.map(|row| row.name.unwrap_or(row.constant));
    Gap::not_modelled(System::Lv2, name.unwrap_or("a system call with no name"))
}

/// The gap of the import `nid`, which the boot bound to no module.
pub(super) fn import_gap(nid: u32) -> Gap {
    let name = cellgov_ps3_abi::nid::lookup(nid).map(|(_, name)| name);
    Gap::not_modelled(System::Lv2, name.unwrap_or("an import with no name"))
        .when("no loaded module exports it")
}

impl Lv2Host {
    /// The runtime sends the yielding thread to the back of its priority queue.
    pub(super) fn dispatch_ppu_thread_yield(&self) -> Lv2Dispatch {
        Lv2Dispatch::immediate(0)
    }

    /// Makes a newly created PPU thread runnable, as the
    /// `lv2_ppu_thread_answers` capture shows.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` if `target` names no thread.
    /// - `CELL_EBUSY` if the thread already started, even if it exited.
    pub(super) fn dispatch_ppu_thread_start(&mut self, target: u64) -> Lv2Dispatch {
        use crate::ppu_thread::{PpuThreadId, StartThread};
        match self.state.ppu_threads.start(PpuThreadId::new(target)) {
            StartThread::Started(unit) => Lv2Dispatch::PpuThreadStart { unit },
            StartThread::UnknownTarget => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            StartThread::AlreadyStarted => Lv2Dispatch::immediate(errno::CELL_EBUSY.into()),
        }
    }

    pub(super) fn dispatch_time_get_timebase_frequency(&self) -> Lv2Dispatch {
        Lv2Dispatch::immediate(cellgov_time::CELL_PPU_TIMEBASE_HZ)
    }

    /// Reports UTC with daylight saving off, independent of the host timezone.
    /// A console writes its own timezone setting instead.
    ///
    /// # Errors
    ///
    /// - `CELL_EFAULT` for a null timezone pointer. The call writes nothing.
    /// - `CELL_EFAULT` for a null summer-time pointer. The timezone write
    ///   precedes this check, as the `lv2_timer_time_tty` capture shows.
    pub(super) fn dispatch_time_get_timezone(
        &self,
        timezone_ptr: u32,
        summer_time_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if let Some(d) = self.efault_if_null(&[timezone_ptr]) {
            return d;
        }
        let zero = 0i32.to_be_bytes();
        let tz_write = Effect::shared_write(
            ByteRange::contiguous_u32(timezone_ptr, 4),
            WritePayload::from_slice(&zero),
            requester,
            tick,
        );
        if summer_time_ptr == 0 {
            return Lv2Dispatch::Immediate {
                code: errno::CELL_EFAULT.into(),
                effects: vec![tz_write],
            };
        }
        let dst_write = Effect::shared_write(
            ByteRange::contiguous_u32(summer_time_ptr, 4),
            WritePayload::from_slice(&zero),
            requester,
            tick,
        );
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![tz_write, dst_write],
        }
    }

    /// Reports the total and available user memory in bytes.
    ///
    /// The kernel charges the loaded image and thread stacks to the same
    /// container. CellGov counts neither here, so it reports more available
    /// memory.
    ///
    /// # Errors
    ///
    /// Returns `CELL_EFAULT` if `mem_info_ptr` is null.
    pub(super) fn dispatch_memory_get_user_memory_size(
        &self,
        mem_info_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if let Some(d) = self.efault_if_null(&[mem_info_ptr]) {
            return d;
        }
        let total = self.user_memory_total();
        let available = self.user_memory_available();
        let mut bytes = [0u8; 8];
        bytes[0..4].copy_from_slice(&total.to_be_bytes());
        bytes[4..8].copy_from_slice(&available.to_be_bytes());
        let write = Effect::shared_write(
            ByteRange::contiguous_u32(mem_info_ptr, 8),
            WritePayload::from_slice(&bytes),
            requester,
            tick,
        );
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![write],
        }
    }

    /// Reports elapsed time as seconds and nanoseconds at dispatch entry.
    ///
    /// # Errors
    ///
    /// Returns `CELL_EFAULT` for a null out-pointer.
    pub(super) fn dispatch_time_get_current_time(
        &self,
        sec_ptr: u32,
        nsec_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if let Some(d) = self.efault_if_null(&[sec_ptr, nsec_ptr]) {
            return d;
        }
        let (sec, nsec) = cellgov_time::ticks_to_sec_nsec(tick.raw());
        let sec_write = Effect::shared_write(
            ByteRange::contiguous_u32(sec_ptr, 8),
            WritePayload::from_slice(&sec.to_be_bytes()),
            requester,
            tick,
        );
        let nsec_write = Effect::shared_write(
            ByteRange::contiguous_u32(nsec_ptr, 8),
            WritePayload::from_slice(&nsec.to_be_bytes()),
            requester,
            tick,
        );
        // Commit seconds before nanoseconds to match kernel write order
        // (tests/micro/lv2/lv2_time_out_read_only).
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![sec_write, nsec_write],
        }
    }

    /// Uses `JOINABLE` to select the thread mode.
    /// CellGov reports an invariant break for other bits if the request passes the flag check.
    ///
    /// # Errors
    ///
    /// Returns `CELL_EPERM` if both `JOINABLE` and `INTERRUPT` are set.
    #[allow(clippy::too_many_arguments, reason = "mirrors the Lv2Request variant")]
    pub(super) fn dispatch_ppu_thread_create_with_flag_log(
        &mut self,
        id_ptr: u32,
        param_ptr: u32,
        arg: u64,
        unk: u64,
        priority: i32,
        stacksize: u64,
        flags: u64,
        threadname_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        let _ = threadname_ptr;
        // The liblv2.sprx wrapper passes zero in argument 3.
        if unk != 0 {
            self.log_invariant_break(
                "dispatch.ppu_thread_create_unconsumed_unk",
                format_args!("sys_ppu_thread_create unk=0x{unk:x} carries a nonzero value"),
            );
        }
        // This refusal precedes the priority and pointer checks, as the
        // `lv2_ppu_thread_answers` capture shows.
        if flags & SYS_PPU_THREAD_CREATE_JOINABLE != 0
            && flags & SYS_PPU_THREAD_CREATE_INTERRUPT != 0
        {
            return Lv2Dispatch::immediate(errno::CELL_EPERM.into());
        }
        let joinable = flags & SYS_PPU_THREAD_CREATE_JOINABLE != 0;
        let other_flags = flags & !SYS_PPU_THREAD_CREATE_JOINABLE != 0;
        if other_flags {
            self.log_invariant_break(
                "dispatch.ppu_thread_create_unmodeled_flags",
                format_args!(
                    "sys_ppu_thread_create flags=0x{flags:x}: \
                     treating as default mode"
                ),
            );
        }
        let priority = priority as u32;
        let answer = self.dispatch_ppu_thread_create(
            id_ptr, param_ptr, arg, priority, stacksize, joinable, requester, rt,
        );
        // A refused create makes no thread that lacks these parts.
        if matches!(answer, Lv2Dispatch::PpuThreadCreate { .. }) {
            if unk != 0 {
                self.assume(Gap::not_modelled(
                    System::Lv2,
                    "the fourth argument of a PPU thread create",
                ));
            }
            if other_flags {
                self.assume(Gap::not_modelled(
                    System::Lv2,
                    "a PPU thread flag other than joinable",
                ));
            }
        }
        answer
    }

    /// `sys_ss_access_control_engine`.
    ///
    /// libsysmodule.sprx publishes one wrapper per `pkg_id` and issues
    /// only 1, 2 and 3. The 2 and 3 wrappers forward the caller's
    /// pointer in `a2` and load zero into `a3`, so `a2` is the out
    /// slot on those paths. A firmware classifier ranks the caller
    /// from the value the 2 wrapper yields.
    ///
    /// - `pkg_id` 1 and 3 require debug-or-root and return ENOSYS for
    ///   a user-perm caller. CellGov gives a privileged caller the same
    ///   answer.
    /// - `pkg_id` 2 writes the CALLING process's program authority id
    ///   to `*a2`. Boot supplies that value from the title SELF's
    ///   identification header via
    ///   [`Lv2Host::set_program_authority_id`]; raw-ELF inputs and
    ///   spawned children serve the retail-application fallback.
    ///   CELL_EFAULT when `a2` is zero or exceeds `u32`.
    /// - Any other `pkg_id` answers the SS-domain status
    ///   [`cellgov_ps3_abi::lv2::ss::SS_ACCESS_CONTROL_UNKNOWN_PKG_ID`],
    ///   sign-extended, and writes nothing, as the
    ///   `lv2_process_queries` capture reads for 0 and 4. All fourteen
    ///   syscall-871 sites in the installed firmware -- eight modules,
    ///   each site an immediate load -- put 1, 2 or 3 in `r3`.
    pub(super) fn dispatch_ss_access_control_engine(
        &mut self,
        pkg_id: u64,
        a2: u64,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        match pkg_id {
            1 | 3 => {
                if self.privilege_of(requester).debug_or_root() {
                    self.assume(Gap::not_modelled(
                        System::Lv2,
                        "the access control packages of a privileged process",
                    ));
                }
                Lv2Dispatch::immediate(errno::CELL_ENOSYS.into())
            }
            2 => self.write_authority_id(a2, requester, tick),
            _ => Lv2Dispatch::immediate(
                cellgov_ps3_abi::lv2::ss::SS_ACCESS_CONTROL_UNKNOWN_PKG_ID as i32 as i64 as u64,
            ),
        }
    }

    /// Access-control `pkg_id` 2: write the caller's program authority
    /// id to `a2`, or EFAULT when `a2` is zero or exceeds `u32`.
    fn write_authority_id(&mut self, a2: u64, requester: UnitId, tick: GuestTicks) -> Lv2Dispatch {
        let Ok(addr @ 1..) = u32::try_from(a2) else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let authid_be = self.authority_id_of(requester).to_be_bytes();
        let write = Effect::shared_write(
            ByteRange::contiguous_u32(addr, 8),
            WritePayload::from_slice(&authid_be),
            requester,
            tick,
        );
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![write],
        }
    }

    /// Returns the program authority ID of the requester's process.
    ///
    /// If the unit names a process that never existed, the boot process
    /// supplies the ID.
    fn authority_id_of(&mut self, requester: UnitId) -> u64 {
        let pid = self.state.processes.process_of_unit(requester);
        if pid != cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID {
            // A spawn does not read the ID from the SELF of the child.
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the authority ID of a spawned process",
            ));
        }
        if let Some(entry) = self.state.processes.get(pid) {
            return entry.authority_id;
        }
        self.log_invariant_break(
            "process.authority_of_unknown_pid",
            format_args!(
                "access-control pkg 2 from {requester:?} bound to \
                 pid {pid:#x} with no table entry; serving the \
                 boot authority id"
            ),
        );
        self.state.processes.boot().authority_id
    }

    /// Reserves a timer ID without timer state.
    pub(super) fn dispatch_timer_create(
        &mut self,
        id_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(id) = self.alloc_id(requester, cellgov_ps3_abi::lv2::process::SYS_TIMER_OBJECT)
        else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        self.state.process_counts.timer_insert(id);
        self.immediate_write_u32(id, id_ptr, requester, tick)
    }

    /// Handles `sys_timer_destroy`.
    ///
    /// # Errors
    ///
    /// Returns `CELL_ESRCH` for an absent ID (`lv2_timer_time_tty`).
    pub(super) fn dispatch_timer_destroy(&mut self, id: u32) -> Lv2Dispatch {
        if self.state.process_counts.timer_remove(id) {
            self.release_id(id);
            Lv2Dispatch::immediate(0)
        } else {
            Lv2Dispatch::immediate(errno::CELL_ESRCH.into())
        }
    }

    /// Reserves a read-write lock ID without lock state.
    pub(super) fn dispatch_rwlock_create(
        &mut self,
        id_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(id) = self.alloc_id(requester, cellgov_ps3_abi::lv2::process::SYS_RWLOCK_OBJECT)
        else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        self.state.process_counts.rwlock_insert(id);
        self.immediate_write_u32(id, id_ptr, requester, tick)
    }

    /// Handles `sys_rwlock_destroy`.
    ///
    /// # Errors
    ///
    /// Returns `CELL_ESRCH` for an absent ID (`lv2_mutex_cond_rwlock_rows`).
    pub(super) fn dispatch_rwlock_destroy(&mut self, id: u32) -> Lv2Dispatch {
        if !self.state.process_counts.rwlock_remove(id) {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        self.release_id(id);
        Lv2Dispatch::immediate(0)
    }

    /// Handles requests at the LV2 host boundary. The runtime routes a guest `sc`
    /// with `LEV` 1 to the hypervisor.
    ///
    /// # Errors
    ///
    /// Returns `CELL_EINVAL` for a nonzero `LEV` at the LV2 host boundary.
    pub(super) fn dispatch_hypercall_rejection(
        &mut self,
        lev: u8,
        r11: u64,
        args: [u64; 8],
    ) -> Lv2Dispatch {
        self.log_invariant_break(
            "dispatch.hypercall_rejected",
            format_args!(
                "sc LEV={lev} r11={r11:#x} from PS3 usermode; \
                 hypercalls are a programming error \
                 (r3={:#x} r4={:#x} r5={:#x} r6={:#x} r7={:#x} r8={:#x} r9={:#x} r10={:#x})",
                args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7],
            ),
        );
        Lv2Dispatch::immediate(errno::CELL_EINVAL.into())
    }

    pub(super) fn dispatch_no_such_syscall(&mut self, number: u64, args: [u64; 8]) -> Lv2Dispatch {
        self.log_call_break(
            "dispatch.no_such_syscall",
            CallNumber::System(number),
            format_args!(
                "is outside the LV2 syscall table (r3={:#x} r4={:#x} r5={:#x} \
                 r6={:#x} r7={:#x} r8={:#x} r9={:#x} r10={:#x}); returning CELL_ENOSYS",
                args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7],
            ),
        );
        Lv2Dispatch::immediate(errno::CELL_ENOSYS.into())
    }

    pub(super) fn dispatch_unsupported_default(
        &mut self,
        number: u64,
        args: [u64; 8],
        tick: cellgov_time::GuestTicks,
    ) -> Lv2Dispatch {
        let witness = self.obs.unsupported_syscalls.entry(number).or_insert(
            super::super::UnsupportedSyscallWitness {
                hits: 0,
                first_hit: tick,
            },
        );
        witness.hits += 1;
        self.log_call_break(
            "dispatch.unsupported_stub",
            CallNumber::System(number),
            format_args!(
                "has no dispatch handler (r3={:#x} r4={:#x} r5={:#x} \
                 r6={:#x} r7={:#x} r8={:#x} r9={:#x} r10={:#x}); returning CELL_ENOSYS",
                args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7],
            ),
        );
        Lv2Dispatch::immediate(errno::CELL_ENOSYS.into())
    }

    pub(super) fn dispatch_malformed_rejection(
        &mut self,
        number: u64,
        reason: &'static str,
        args: [u64; 8],
    ) -> Lv2Dispatch {
        self.log_call_break(
            "dispatch.malformed_syscall",
            CallNumber::System(number),
            format_args!(
                "rejected: {reason} (r3={:#x} r4={:#x} r5={:#x} \
                 r6={:#x} r7={:#x} r8={:#x} r9={:#x} r10={:#x})",
                args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7],
            ),
        );
        Lv2Dispatch::immediate(errno::CELL_EINVAL.into())
    }

    pub(super) fn dispatch_unresolved_import(
        &mut self,
        nid: u32,
        _requester: cellgov_event::UnitId,
    ) -> Lv2Dispatch {
        // The trampoline carries only the NID. The GOT patcher records every
        // library that fails to resolve that NID.
        let requested_from = match self.obs.unresolved_import_requesters.get(&nid) {
            Some(libs) if !libs.is_empty() => {
                let list = libs.iter().map(String::as_str).collect::<Vec<_>>();
                format!(", imported from {}", list.join(", "))
            }
            _ => String::new(),
        };
        match cellgov_ps3_abi::nid::lookup(nid) {
            Some((module, name)) => {
                let module_label = if module.is_empty() {
                    "<unknown>"
                } else {
                    module
                };
                self.log_invariant_break(
                    "dispatch.unresolved_import",
                    format_args!(
                        "GOT slot for NID 0x{nid:08x} ({module_label}::{name}{requested_from}) \
                         was not bound by patch_got_atomic; returning CELL_EINVAL",
                    ),
                );
            }
            None => {
                self.log_invariant_break(
                    "dispatch.unresolved_import",
                    format_args!(
                        "GOT slot for NID 0x{nid:08x} (no name in NID db{requested_from}) was \
                         not bound by patch_got_atomic; returning CELL_EINVAL",
                    ),
                );
            }
        }
        Lv2Dispatch::immediate(errno::CELL_EINVAL.into())
    }
}

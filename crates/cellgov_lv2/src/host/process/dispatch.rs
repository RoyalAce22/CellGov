//! `sys_process` dispatch handlers.

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::Lv2Dispatch;
use crate::host::guest_struct::read_be_u64;
use crate::host::{Lv2Host, Lv2Runtime};
use crate::thread_group::SetLimitsError;
use cellgov_time::GuestTicks;

/// `sys_memory_access_right_raw_spu` flag bit.
const SYS_MEMORY_ACCESS_RIGHT_RAW_SPU: u64 = 0x0000_0000_0000_0001;
/// `sys_memory_access_right_spu_thr` flag bit.
const SYS_MEMORY_ACCESS_RIGHT_SPU_THR: u64 = 0x0000_0000_0000_0002;

/// Maximum number of argv entries read from the marshalled table, including its null terminator.
const SPAWN_TABLE_MAX_ENTRIES: usize = 256;
/// Cap on a marshalled path/argv string read.
const SPAWN_STRING_MAX_LEN: usize = 1024;

impl Lv2Host {
    /// Returns `CELL_OK` for boot-process exit so the calling unit can commit its batch.
    /// The runtime finishes every unit of the process that exits and records a child's status
    /// for later polls.
    pub(in crate::host) fn dispatch_process_exit(&self, code: i32, source: UnitId) -> Lv2Dispatch {
        let pid = self.state.processes.process_of_unit(source);
        if pid == cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID {
            return Lv2Dispatch::immediate(0u64);
        }
        Lv2Dispatch::ProcessExitChild {
            pid,
            code,
            effects: vec![],
        }
    }

    /// Handles an exit request with arguments in [`cellgov_ps3_abi::lv2::process::exit2_param`].
    /// An empty argv requests ordinary exit. A nonempty argv requests exitspawn into `argv[0]`.
    /// CellGov records an invariant break for exitspawn and handles it as ordinary exit.
    /// Ordinary exit releases a held memory container. The kernel's exitspawn path keeps it
    /// across the handoff. How the handoff resizes the default container is unestablished.
    /// The dispatch logs a nonzero `arg4` for diagnostics.
    pub(in crate::host) fn dispatch_process_exit2(
        &mut self,
        code: i32,
        arg_ptr: u32,
        arg_size: u32,
        arg4: u64,
        source: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        if arg4 != 0 {
            self.log_invariant_break(
                "process.exit2_unconsumed_arg4",
                format_args!("process exit2 carried nonzero fourth arg {arg4:#x}; not consumed",),
            );
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the fourth argument of a process exit",
            ));
        }
        let argv_slot = u64::from(arg_ptr)
            + u64::from(cellgov_ps3_abi::lv2::process::exit2_param::ARGV_ARRAY_OFFSET);
        let argv0 = read_be_u64(rt, argv_slot).and_then(|args_array| read_be_u64(rt, args_array));
        match argv0 {
            None => {
                // The dispatch still exits if it cannot read the argv pointers.
                self.log_invariant_break(
                    "process.exit2_param_unreadable",
                    format_args!(
                        "_sys_process_exit2 param block at {arg_ptr:#x} \
                         (arg_size={arg_size:#x}) unreadable; treating as \
                         plain process exit"
                    ),
                );
                const PARAMETERS: Gap =
                    Gap::not_modelled(System::Lv2, "the parameters of a process exit")
                        .when("their block is not readable");
                self.assume(PARAMETERS);
            }
            Some(0) => {}
            Some(path_ptr) => {
                let path = rt
                    .read_committed_until(path_ptr, SPAWN_STRING_MAX_LEN, 0)
                    .map(|b| String::from_utf8_lossy(&b).into_owned())
                    .unwrap_or_else(|| String::from("<unreadable>"));
                self.log_invariant_break(
                    "process.exitspawn_not_modeled",
                    format_args!(
                        "_sys_process_exit2 with non-empty argv (argv[0]={path}, \
                         arg_size={arg_size:#x}): plain process exit"
                    ),
                );
                self.assume(Gap::not_modelled(
                    System::Lv2,
                    "the program that a process exit starts",
                ));
            }
        }
        self.dispatch_process_exit(code, source)
    }

    /// Start a child process from a SELF image in the content store.
    /// The block begins with the table offset. Each pointer in the argv and envp lists
    /// is 8 bytes. A null pointer ends each list.
    /// The dispatch uses `argv[0]` as the SELF path. CellGov does not pass argv or envp to the
    /// child yet.
    /// The runtime loads the image in a fresh child address space.
    ///
    /// # Errors
    ///
    /// - `CELL_EFAULT` if the pid output is inaccessible.
    /// - `CELL_EFAULT` if a required pointer-table read is inaccessible.
    /// - `CELL_EFAULT` if the table offset is outside `block_size`.
    /// - `CELL_EFAULT` if the bounded walk lacks an argv terminator.
    /// - `CELL_EFAULT` if argv is empty.
    /// - `CELL_EFAULT` if `argv[0]` is unreadable.
    /// - `CELL_ENOENT` if the content store lacks the image at `argv[0]`.
    /// - `CELL_EAGAIN` if CellGov exhausts its child pids. The console error is unknown.
    /// - `CELL_EFAULT` if the runtime spawn loader refuses the image. The runtime removes the
    ///   new pid and address space.
    /// - `CELL_ENOSYS` if the runtime lacks a spawn loader or PPU factory.
    /// - `CELL_ENOMEM` if the runtime has no free address-space id.
    ///
    /// The dispatch logs nonzero trailing arguments in `unconsumed`.
    ///
    /// Facts: `hw.ppu.process_pointer_arrays`.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::host) fn dispatch_process_spawn(
        &mut self,
        pid_out_ptr: u32,
        prio: i32,
        flags: u64,
        block_ptr: u32,
        block_size: u32,
        data_word: u64,
        unconsumed: [u64; 2],
        source: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        if unconsumed != [0; 2] {
            self.log_invariant_break(
                "process.spawn_unconsumed_args",
                format_args!(
                    "process spawn carried nonzero trailing args \
                     [{:#x}, {:#x}]; not consumed",
                    unconsumed[0], unconsumed[1],
                ),
            );
        }
        if flags != 0 {
            // The loader sets the child stack size. The trace records any nonzero selection in
            // the spawn flags.
            self.log_invariant_break(
                "process.spawn_flags_not_modeled",
                format_args!(
                    "process spawn flags {flags:#x}: the child \
                     primary-stack-size request is dropped"
                ),
            );
        }
        if data_word != 0 {
            self.log_invariant_break(
                "process.spawn_data_word_not_modeled",
                format_args!(
                    "process spawn data word {data_word:#x} not consumed; \
                     the child never observes it"
                ),
            );
        }
        if !rt.writable(u64::from(pid_out_ptr), 4) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let Some(table_off) = read_be_u64(rt, u64::from(block_ptr)) else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        if table_off >= u64::from(block_size) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let table_base = u64::from(block_ptr) + table_off;
        // The caller's block extent must contain the argv pointers and their null terminator.
        let in_block_entries = (u64::from(block_size) - table_off) / 8;
        let walk_limit = in_block_entries.min(SPAWN_TABLE_MAX_ENTRIES as u64);
        let mut path: Option<Vec<u8>> = None;
        let mut argv_terminated = false;
        for idx in 0..walk_limit {
            let Some(entry) = read_be_u64(rt, table_base + idx * 8) else {
                return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
            };
            if entry == 0 {
                argv_terminated = true;
                break;
            }
            if idx == 0 {
                path = rt
                    .read_committed_until(entry, SPAWN_STRING_MAX_LEN, 0)
                    .map(|b| b.to_vec());
            }
        }
        if !argv_terminated {
            self.log_invariant_break(
                "process.spawn_table_unterminated",
                format_args!(
                    "spawn pointer table has no argv NULL terminator within \
                     the walked bound (block_size={block_size:#x}, \
                     table_off={table_off:#x}, walked={walk_limit}); rejecting"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let Some(path) = path else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let Some(record) = self.state.content.lookup_by_path(&path) else {
            // CellGov does not look for the file in its mounts.
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a program that the boot did not register",
            ));
            return Lv2Dispatch::immediate(errno::CELL_ENOENT.into());
        };
        let elf_bytes = record.elf_bytes.clone();
        let pid = self.state.processes.next_child_pid();
        let ppid = self.state.processes.process_of_unit(source);
        let inserted = self.state.processes.insert_child(
            pid,
            super::ProcessEntry {
                ppid,
                authority_id: cellgov_ps3_abi::format::sce::RETAIL_APP_PROGRAM_AUTHORITY_ID,
                control_flags1: 0,
                exit_status: None,
                module_registered: false,
            },
        );
        if !inserted {
            // At the saturated child pid, an occupied entry means the pid allocator is
            // exhausted.
            self.log_invariant_break(
                "process.spawn_pid_space_exhausted",
                format_args!("next_child_pid returned occupied pid {pid:#x}; spawn rejected"),
            );
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        }
        // Only a spawn that makes a child drops these parts.
        self.assume_dropped_spawn_parts(unconsumed, flags, data_word);
        Lv2Dispatch::ProcessSpawn {
            pid,
            pid_out_ptr,
            prio,
            path,
            elf_bytes,
            effects: vec![],
        }
    }

    /// Records the parts of a spawn request that the child does not get.
    fn assume_dropped_spawn_parts(&mut self, unconsumed: [u64; 2], flags: u64, data_word: u64) {
        if unconsumed != [0; 2] {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the trailing arguments of a process spawn",
            ));
        }
        if flags != 0 {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the flags of a process spawn",
            ));
        }
        if data_word != 0 {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the data word of a process spawn",
            ));
        }
        // CellGov gives the child no argv and no envp, whatever the table holds.
        self.assume(Gap::not_modelled(
            System::Lv2,
            "the arguments and environment of a spawned process",
        ));
    }

    /// Return the process status as the syscall result.
    ///
    /// - [`SYS_PROCESS_STATUS_LIVE`] for a live process or the boot process's parent.
    /// - `CELL_ESRCH` for a pid that never existed.
    /// - `CELL_ESRCH` for an exited child. The console answer for this case is unknown.
    ///
    /// [`SYS_PROCESS_STATUS_LIVE`]: cellgov_ps3_abi::lv2::process::SYS_PROCESS_STATUS_LIVE
    ///
    /// Facts: `lv2.process.status_live`, `lv2.process.status_unknown_pid`.
    pub(in crate::host) fn dispatch_process_get_status(&mut self, pid: u32) -> Lv2Dispatch {
        let (live, exited) = match self.state.processes.get(pid) {
            Some(entry) => (entry.exit_status.is_none(), entry.exit_status.is_some()),
            None => (pid == self.state.processes.boot().ppid, false),
        };
        if exited {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the status of an exited process",
            ));
        }
        let code = if live {
            cellgov_ps3_abi::lv2::process::SYS_PROCESS_STATUS_LIVE
        } else {
            errno::CELL_ESRCH.into()
        };
        Lv2Dispatch::immediate(code)
    }

    /// An unbound unit belongs to the boot process.
    pub(in crate::host) fn dispatch_process_get_pid(&self, source: UnitId) -> Lv2Dispatch {
        Lv2Dispatch::immediate(self.state.processes.process_of_unit(source).into())
    }

    /// `sys_process_getppid`: the calling process's parent pid -- for
    /// a spawned child, the pid of the process that spawned it.
    pub(in crate::host) fn dispatch_process_get_ppid(&mut self, source: UnitId) -> Lv2Dispatch {
        let pid = self.state.processes.process_of_unit(source);
        let ppid = match self.state.processes.get(pid) {
            Some(entry) => entry.ppid,
            None => {
                self.log_invariant_break(
                    "process.ppid_of_unknown_pid",
                    format_args!(
                        "getppid from {source:?} bound to pid {pid:#x} with \
                         no table entry; serving the boot ppid"
                    ),
                );
                cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PPID
            }
        };
        Lv2Dispatch::immediate(ppid.into())
    }

    /// Return zero for the PPU GUID.
    /// CellGov returns the same answer for images with an embedded GUID.
    ///
    /// Facts: `lv2.process.guid_absent`.
    pub(in crate::host) fn dispatch_process_get_ppu_guid(&self) -> Lv2Dispatch {
        Lv2Dispatch::immediate(0)
    }

    /// `sys_process_is_stack`: 1 when `addr` is in any tracked PPU
    /// thread's `[stack_base, stack_base + stack_size)`, else 0.
    pub(in crate::host) fn dispatch_process_is_stack(&self, addr: u32) -> Lv2Dispatch {
        let on_stack = self.state.ppu_threads.iter_ids().any(|tid| {
            let attrs = match self.state.ppu_threads.get(tid) {
                Some(t) => &t.attrs,
                None => return false,
            };
            let end = attrs.stack_base.saturating_add(attrs.stack_size);
            (attrs.stack_base..end).contains(&addr)
        });
        Lv2Dispatch::immediate(if on_stack { 1 } else { 0 })
    }

    /// Check whether an address accepts an SPU lock-line reservation.
    /// `flags` must specify RAW_SPU, SPU_THR, or both. The high nibble of the address selects
    /// the result:
    ///
    /// - `0x0`, `0x1`, `0x2`, `0xC` and `0xE`: `CELL_OK`.
    /// - `0xD`: `CELL_EPERM` for the PPU stack.
    /// - `0xF`: `CELL_EPERM` with RAW_SPU, and `CELL_OK` otherwise.
    /// - Other values: `CELL_EINVAL`. CellGov lacks the region state for these addresses.
    pub(in crate::host) fn dispatch_process_is_spu_lock_line_reservation_address(
        &mut self,
        addr: u32,
        flags: u64,
    ) -> Lv2Dispatch {
        let known_bits = SYS_MEMORY_ACCESS_RIGHT_SPU_THR | SYS_MEMORY_ACCESS_RIGHT_RAW_SPU;
        if flags == 0 || (flags & !known_bits) != 0 {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let code = match addr >> 28 {
            0x0 | 0x1 | 0x2 | 0xc | 0xe => 0u64,
            0xf => {
                if flags & SYS_MEMORY_ACCESS_RIGHT_RAW_SPU != 0 {
                    errno::CELL_EPERM.into()
                } else {
                    0
                }
            }
            0xd => errno::CELL_EPERM.into(),
            _ => {
                self.assume(Gap::not_modelled(
                    System::Lv2,
                    "the SPU access rights of a mapped area",
                ));
                errno::CELL_EINVAL.into()
            }
        };
        Lv2Dispatch::Immediate {
            code,
            effects: vec![],
        }
    }

    /// Reserve `max_raw_spu` physical SPUs from the caller's process pool for Raw SPUs.
    /// The rest of the pool serves SPU thread groups. The call accepts zero as `max_usable_spu`.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` if `max_raw_spu` exceeds the Raw SPU maximum.
    /// - `CELL_EBUSY` if existing Raw SPUs or thread groups exceed their share of the new split.
    ///
    /// Facts: `lv2.process.spu_initialize_zero`.
    pub(in crate::host) fn dispatch_spu_initialize(
        &mut self,
        _max_usable_spu: u32,
        max_raw_spu: u32,
        requester: UnitId,
    ) -> Lv2Dispatch {
        let pid = self.state.processes.process_of_unit(requester);
        let live_raw = self.state.raw_spus.len();
        match self.state.groups.set_raw_limit(pid, max_raw_spu, live_raw) {
            Ok(()) => Lv2Dispatch::immediate(0),
            Err(SetLimitsError::Invalid { .. }) => {
                Lv2Dispatch::immediate(errno::CELL_EINVAL.into())
            }
            Err(SetLimitsError::Busy { .. }) => Lv2Dispatch::immediate(errno::CELL_EBUSY.into()),
        }
    }

    /// Writes the class's active-object count as a 32-bit value.
    /// A supported class with no CellGov count reports zero.
    ///
    /// # Errors
    ///
    /// In check order:
    ///
    /// - `CELL_EINVAL` for an unsupported class.
    /// - `CELL_EFAULT` if `count_out_ptr` is null.
    pub(in crate::host) fn dispatch_process_get_number_of_object(
        &mut self,
        class_id: u32,
        count_out_ptr: u32,
        source: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        use cellgov_ps3_abi::lv2::process::{
            ALL_PROCESS_OBJECT_CLASS_IDS, COUNTED_PROCESS_OBJECT_CLASS_IDS,
        };
        if !COUNTED_PROCESS_OBJECT_CLASS_IDS.contains(&class_id) {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if let Some(refusal) = self.efault_if_null(&[count_out_ptr]) {
            return refusal;
        }
        if !ALL_PROCESS_OBJECT_CLASS_IDS.contains(&class_id) {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the count of this class of objects",
            ));
        }
        let count = self.state.process_counts.count_for_class(class_id, self);
        self.immediate_write_u32(count, count_out_ptr, source, tick)
    }

    /// Write the version value from the ELF's `process_param_t` record.
    /// If boot does not call [`Lv2Host::set_sdk_version`], the value stays at
    /// `SYS_PROCESS_PARAM_SDK_VERSION_UNKNOWN`.
    ///
    /// Facts: `lv2.process.sdk_version_absent`, `lv2.process.sdk_version_record`.
    pub(in crate::host) fn dispatch_process_get_sdk_version(
        &self,
        version_out_ptr: u32,
        source: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let version: u32 = self.sdk_version();
        let write = Effect::shared_write(
            ByteRange::contiguous_u32(version_out_ptr, 4),
            WritePayload::from_slice(&version.to_be_bytes()),
            source,
            tick,
        );
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![write],
        }
    }

    /// Write a 64-byte record for the boot title's PARAM.SFO.
    /// Byte zero is `0x01`. The title ID from [`Lv2Host::set_title_id`] starts at byte one.
    /// The remaining bytes are zero.
    ///
    /// # Errors
    ///
    /// `CELL_EFAULT` if the buffer is null. The call writes nothing.
    ///
    /// Facts: `lv2.process.paramsfo_title_id`, `lv2.process.paramsfo_extra_fields`.
    pub(in crate::host) fn dispatch_process_get_paramsfo(
        &mut self,
        buf_ptr: u32,
        source: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if buf_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        use cellgov_ps3_abi::lv2::process::paramsfo;
        if self.derived.title_id == [0; paramsfo::TITLE_ID_LEN] {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the PARAM.SFO record of a program with no title ID",
            ));
        }
        let mut record = [0u8; paramsfo::RECORD_LEN];
        record[0] = paramsfo::LEAD_BYTE;
        record[paramsfo::TITLE_ID_OFFSET..paramsfo::TITLE_ID_OFFSET + paramsfo::TITLE_ID_LEN]
            .copy_from_slice(&self.derived.title_id);
        let write = Effect::shared_write(
            ByteRange::contiguous_u32(buf_ptr, paramsfo::RECORD_LEN as u32),
            WritePayload::from_slice(&record),
            source,
            tick,
        );
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![write],
        }
    }
}

#[cfg(test)]
#[path = "tests/dispatch_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/sdk_version_console_tests.rs"]
mod sdk_version_console_tests;

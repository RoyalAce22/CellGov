//! The `_sys_prx_*` module and library registration arms, and the manual import linking they run.

use std::collections::BTreeMap;

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;
use cellgov_time::GuestTicks;

use crate::dispatch::Lv2Dispatch;
use crate::host::guest_struct::{read_be_u32, read_be_u64, GuestStruct};
use crate::host::{Lv2Host, Lv2Observability, Lv2Runtime};

impl Lv2Host {
    /// Models CoreOS manual imports against the firmware export map.
    ///
    /// After the caller and option pass validation, a clear bit 0 of `type` means success without binding.
    /// The first such call marks a non-CoreOS process as registered. The
    /// `lv2_prx_register` and `lv2_prx_register_type` captures establish the
    /// `CELL_EAGAIN` refusal after process startup.
    /// The answers while liblv2.sprx starts are unprobed.
    ///
    /// See the [option layout](cellgov_ps3_abi::lv2::prx::register_module_option)
    /// and [`Self::link_manual_imports`].
    ///
    /// # Errors
    ///
    /// In precedence order:
    ///
    /// 1. `CELL_EINVAL` if `pOpt` is null or does not fit in 32 bits.
    ///    See [`Lv2Host::narrow_u32_args`] for the width check.
    /// 2. `CELL_EAGAIN` for a registered process that is not CoreOS.
    /// 3. Check the option structure.
    ///    - `CELL_EFAULT` if `pOpt` plus the fixed option prefix length exceeds the 32-bit guest address range.
    ///    - `CELL_EFAULT` if a required field is unreadable.
    ///    - `CELL_EINVAL` if the size names none of the three modelled forms.
    /// 4. `CELL_PRX_ERROR_ELF_IS_REGISTERED` when a non-CoreOS process requests binding.
    ///    The startup binding call in `liblv2.sprx` accepts this refusal as success.
    pub(in crate::host::dispatch_route) fn dispatch_prx_register_module(
        &mut self,
        args: [u64; 8],
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        use cellgov_ps3_abi::lv2::prx::{
            register_module_option as opt_layout, CELL_PRX_ERROR_ELF_IS_REGISTERED,
        };
        use cellgov_ps3_abi::lv2::syscall;

        let Some([opt]) =
            self.narrow_u32_args(syscall::SYS_PRX_REGISTER_MODULE, [("pOpt", args[1])])
        else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        if opt == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let coreos = self.is_coreos_process_of(requester);
        let pid = self.state.processes.process_of_unit(requester);
        if !coreos
            && self
                .state
                .processes
                .get(pid)
                .is_some_and(|entry| entry.module_registered)
        {
            self.obs.prx_register_module_count += 1;
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        }
        // This bound keeps every field address in the 32-bit guest address space.
        if opt.checked_add(opt_layout::TOUCHED_LEN).is_none() {
            self.log_invariant_break(
                "dispatch.prx_register_module_p_opt_wraps",
                format_args!(
                    "_sys_prx_register_module option struct [pOpt, pOpt+{touched:#x}) wraps \
                     u32: pOpt={opt:#010x}; returning CELL_EFAULT (struct does not fit in the \
                     32-bit guest address space)",
                    touched = opt_layout::TOUCHED_LEN
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let Some(size) = read_be_u64(rt, u64::from(opt)) else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let (module_type, stub_ea, stub_size) = match size {
            s if opt_layout::LEGACY_SIZES.contains(&s) => (0u64, 0u32, 0u32),
            opt_layout::SIZE => {
                let Some(t) = read_be_u64(rt, u64::from(opt + opt_layout::TYPE_OFFSET)) else {
                    return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
                };
                let (Some(ea), Some(sz)) = (
                    read_be_u32(rt, u64::from(opt + opt_layout::STUB_EA_OFFSET)),
                    read_be_u32(rt, u64::from(opt + opt_layout::STUB_SIZE_OFFSET)),
                ) else {
                    return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
                };
                (t, ea, sz)
            }
            _ => {
                self.log_invariant_break(
                    "dispatch.prx_register_module_unknown_struct_size",
                    format_args!(
                        "_sys_prx_register_module pOpt={opt:#010x} declares size={size:#x}, \
                         none of the modelled forms; that layout's offsets are unestablished, \
                         so no field is read and CELL_EINVAL is returned"
                    ),
                );
                // [OFW-4.93 lv2_kernel a:0x8000000000081054-0x8000000000081118] The kernel gives this error for a size other than 0x1C, 0x20 and 0x30.
                return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
            }
        };
        self.obs.prx_register_module_count += 1;

        if module_type & opt_layout::TYPE_MANUAL_IMPORTS == 0 {
            if !coreos {
                if let Some(mut entry) = self.state.processes.get_mut(pid) {
                    entry.module_registered = true;
                }
            }
            return Lv2Dispatch::immediate(0);
        }
        if !coreos {
            return Lv2Dispatch::immediate(cellgov_ps3_abi::lv2::prx::return_code(
                CELL_PRX_ERROR_ELF_IS_REGISTERED,
            ));
        }
        self.obs.prx_register_module_manual_count += 1;
        let effects = self.link_manual_imports(stub_ea, stub_size, requester, rt, tick);
        Lv2Dispatch::Immediate { code: 0, effects }
    }

    /// Builds one write per resolved slot in a manual import table.
    ///
    /// Read the guest table through the runtime. An unreadable entry header ends
    /// traversal. See [`link_entry_nids`] for NID failures and unresolved slots.
    fn link_manual_imports(
        &mut self,
        stub_ea: u32,
        stub_size: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Vec<Effect> {
        let mut effects = Vec::new();
        let Some(table_end) = stub_ea.checked_add(stub_size) else {
            self.log_invariant_break(
                "dispatch.prx_register_module_table_wraps",
                format_args!(
                    "import table [0x{stub_ea:08x}, +0x{stub_size:x}) wraps u32; \
                     nothing linked"
                ),
            );
            return effects;
        };
        let mut cursor = stub_ea;
        while cursor < table_end {
            let Some(entry) = self.read_import_entry(cursor, table_end, rt) else {
                break;
            };
            let name = self.import_library_name(&entry, rt);
            let library = name.and_then(|name| self.derived.firmware_exports.get(&name));
            let linked = link_entry_nids(
                &entry,
                library,
                &mut self.obs,
                requester,
                rt,
                tick,
                &mut effects,
            );
            if let Err(stop) = linked {
                self.log_nid_stop(&entry, stop);
            }
            let Some(next) = self.next_import_entry(&entry, table_end) else {
                break;
            };
            cursor = next;
        }
        effects
    }

    /// The import entry header at `cursor`, or `None` when the walk
    /// stops at it: the header is unreadable, or declares a size below
    /// the minimum.
    fn read_import_entry(
        &mut self,
        cursor: u32,
        table_end: u32,
        rt: &dyn Lv2Runtime,
    ) -> Option<ImportEntry> {
        use cellgov_ps3_abi::format::elf::{
            PRX_IMPORT_ENTRY_MIN_SIZE, PRX_IMPORT_NAME_PTR_OFFSET, PRX_IMPORT_NIDS_PTR_OFFSET,
            PRX_IMPORT_NUM_FUNC_OFFSET, PRX_IMPORT_SIZE_OFFSET, PRX_IMPORT_STUB_PTR_OFFSET,
        };
        let Some(hdr) = rt.read_committed(u64::from(cursor), PRX_IMPORT_ENTRY_MIN_SIZE as usize)
        else {
            self.log_invariant_break(
                "dispatch.prx_register_module_entry_unreadable",
                format_args!(
                    "import entry header at 0x{cursor:08x} is unreadable; the walk \
                     stops short of the table end 0x{table_end:08x}"
                ),
            );
            return None;
        };
        let entry_size = hdr[PRX_IMPORT_SIZE_OFFSET];
        if entry_size < PRX_IMPORT_ENTRY_MIN_SIZE {
            self.log_invariant_break(
                "dispatch.prx_register_module_entry_size_invalid",
                format_args!(
                    "import entry at 0x{cursor:08x} declares size {entry_size} below the \
                     {PRX_IMPORT_ENTRY_MIN_SIZE}-byte minimum; the walk stops short of \
                     the table end 0x{table_end:08x}"
                ),
            );
            return None;
        }
        let entry = GuestStruct::new(hdr);
        Some(ImportEntry {
            at: cursor,
            size: entry_size,
            func_count: entry.u16_at(PRX_IMPORT_NUM_FUNC_OFFSET),
            nids_ptr: entry.u32_at(PRX_IMPORT_NIDS_PTR_OFFSET),
            stub_ptr: entry.u32_at(PRX_IMPORT_STUB_PTR_OFFSET),
            name_ptr: entry.u32_at(PRX_IMPORT_NAME_PTR_OFFSET),
        })
    }

    /// Decodes a guest library name into the key for `firmware_exports`.
    ///
    /// Use the same length cap and lossy decoding as `cellgov_ppu::prx::read_cstring`
    /// and `cellgov_ppu::sprx::parse::read_cstring` so both paths produce the same key.
    /// If this method returns `None`, the caller still reads the NIDs to count unresolved imports.
    fn import_library_name(&mut self, entry: &ImportEntry, rt: &dyn Lv2Runtime) -> Option<String> {
        use cellgov_ps3_abi::format::elf::PRX_NAME_MAX_LEN;
        let name_ptr = entry.name_ptr;
        if let Some(bytes) = rt.read_committed_until(u64::from(name_ptr), PRX_NAME_MAX_LEN, 0) {
            return Some(String::from_utf8_lossy(&bytes).into_owned());
        }
        let (cursor, func_count) = (entry.at, entry.func_count);
        self.log_invariant_break(
            "dispatch.prx_register_module_name_unreadable",
            format_args!(
                "import entry at 0x{cursor:08x}: library-name pointer \
                 0x{name_ptr:08x} is unreadable or unterminated within \
                 {PRX_NAME_MAX_LEN} bytes; its {func_count} import NID(s) \
                 stay unresolved",
            ),
        );
        None
    }

    fn log_nid_stop(&mut self, entry: &ImportEntry, stop: NidStop) {
        let ImportEntry {
            at: cursor,
            func_count,
            nids_ptr,
            stub_ptr,
            ..
        } = *entry;
        match stop {
            NidStop::Wraps { index: i } => self.log_invariant_break(
                "dispatch.prx_register_module_nid_table_truncated",
                format_args!(
                    "import entry at 0x{cursor:08x}: NID slot {i} of {func_count} \
                     wraps u32 (nids=0x{nids_ptr:08x} stubs=0x{stub_ptr:08x}); the \
                     remaining NIDs stay unresolved"
                ),
            ),
            NidStop::Unreadable { index: i, nid_at } => self.log_invariant_break(
                "dispatch.prx_register_module_nid_table_truncated",
                format_args!(
                    "import entry at 0x{cursor:08x}: NID {i} of {func_count} at \
                     0x{nid_at:08x} is unreadable; the remaining NIDs stay unresolved"
                ),
            ),
        }
    }

    /// The address of the entry after `entry`, or `None` when it wraps
    /// u32.
    fn next_import_entry(&mut self, entry: &ImportEntry, table_end: u32) -> Option<u32> {
        let (cursor, entry_size) = (entry.at, entry.size);
        let next = cursor.checked_add(u32::from(entry_size));
        if next.is_none() {
            self.log_invariant_break(
                "dispatch.prx_register_module_entry_advance_wraps",
                format_args!(
                    "import entry at 0x{cursor:08x} plus its size {entry_size} wraps u32; \
                     the walk stops short of the table end 0x{table_end:08x}"
                ),
            );
        }
        next
    }

    /// Checks the descriptor address for `_sys_prx_register_library` (486).
    ///
    /// The boot loader publishes the firmware exports. This call does not
    /// add exports or attach the descriptor to a loaded module.
    ///
    /// # Errors
    ///
    /// - `CELL_EFAULT` if `library` is null or unmapped.
    /// - `CELL_EINVAL` if `library` carries high bits.
    pub(in crate::host::dispatch_route) fn dispatch_prx_register_library(
        &mut self,
        args: [u64; 8],
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        use cellgov_ps3_abi::lv2::syscall;

        let Some([library]) =
            self.narrow_u32_args(syscall::SYS_PRX_REGISTER_LIBRARY, [("library", args[0])])
        else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        if library == 0 || rt.read_committed(u64::from(library), 1).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        self.assume(Gap::not_modelled(
            System::Lv2,
            "the exports of a library that a module registers",
        ));
        Lv2Dispatch::immediate(0)
    }
}

/// The header fields of one import entry, read at `at`.
#[derive(Clone, Copy)]
struct ImportEntry {
    at: u32,
    size: u8,
    func_count: u16,
    nids_ptr: u32,
    stub_ptr: u32,
    name_ptr: u32,
}

/// Where an entry's NID walk stopped short of its count.
enum NidStop {
    /// NID slot `index` wraps u32.
    Wraps { index: u32 },
    /// NID `index`, at `nid_at`, is unreadable.
    Unreadable { index: u32, nid_at: u64 },
}

/// Write the export address of each of `entry`'s NIDs that `library`
/// exports into its GOT slot, one effect per slot in table order.
///
/// A NID the library does not export keeps the guest's stub address.
/// The walk stops at the first slot that wraps u32 or NID that is
/// unreadable, and answers where.
fn link_entry_nids(
    entry: &ImportEntry,
    library: Option<&BTreeMap<u32, u32>>,
    obs: &mut Lv2Observability,
    requester: UnitId,
    rt: &dyn Lv2Runtime,
    tick: GuestTicks,
    effects: &mut Vec<Effect>,
) -> Result<(), NidStop> {
    for i in 0..u32::from(entry.func_count) {
        let (Some(nid_at), Some(slot_at)) = (
            entry.nids_ptr.checked_add(i * 4).map(u64::from),
            entry.stub_ptr.checked_add(i * 4).map(u64::from),
        ) else {
            return Err(NidStop::Wraps { index: i });
        };
        let Some(nid) = read_be_u32(rt, nid_at) else {
            return Err(NidStop::Unreadable { index: i, nid_at });
        };
        let Some(&opd) = library.and_then(|lib| lib.get(&nid)) else {
            obs.prx_register_module_unresolved += 1;
            continue;
        };
        effects.push(Effect::shared_write(
            ByteRange::contiguous_u32(slot_at as u32, 4),
            WritePayload::from_slice(&opd.to_be_bytes()),
            requester,
            tick,
        ));
        obs.prx_register_module_linked += 1;
    }
    Ok(())
}

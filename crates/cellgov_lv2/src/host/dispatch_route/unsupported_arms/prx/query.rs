//! Handles PRX module list and name queries.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;
use cellgov_time::GuestTicks;

use crate::dispatch::Lv2Dispatch;
use crate::host::guest_struct::{read_be_u32, read_be_u64};
use crate::host::{Lv2Host, Lv2Runtime};

impl Lv2Host {
    /// Stage a big-endian `u64` write to guest memory.
    pub(super) fn write_be_u64(
        &self,
        requester: UnitId,
        addr: u32,
        value: u64,
        tick: GuestTicks,
    ) -> Effect {
        Effect::shared_write(
            ByteRange::contiguous_u32(addr, 8),
            WritePayload::from_slice(&value.to_be_bytes()),
            requester,
            tick,
        )
    }

    /// Answers `_sys_prx_get_module_list` (494).
    ///
    /// With the fill-list flag clear, the call skips the option struct, which may be null.
    /// The fill reads only `size`, `max` and `idlist` from the option struct.
    /// It writes IDs in registry key order and stops at `pInfo->max` or before the first
    /// slot outside the 32-bit guest address space. With a null `idlist`, the fill
    /// writes a zero count to `pInfo->count`. The ID and count writes share one
    /// `Lv2Dispatch::Immediate` for commit together.
    ///
    /// See [`cellgov_ps3_abi::lv2::prx::get_module_list_option`] for the layout.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` if `pInfo` carries high bits, per [`Lv2Host::narrow_u32_args`].
    ///   This check precedes the fill-list flag check.
    /// - With the fill-list flag set, `CELL_EFAULT` in these cases:
    ///   - `pInfo` is null. The console stops instead (`tests/micro/console_crashes.md`).
    ///   - `pInfo` plus the length of the accessed prefix exceeds the 32-bit guest address range.
    ///   - A required field is unreadable.
    /// - With the fill-list flag set, `CELL_EINVAL` for a `size` outside
    ///   [`get_module_list_option::ACCEPTED_SIZES`].
    ///
    /// [`get_module_list_option::ACCEPTED_SIZES`]:
    ///     cellgov_ps3_abi::lv2::prx::get_module_list_option::ACCEPTED_SIZES
    pub(in crate::host::dispatch_route) fn dispatch_prx_get_module_list(
        &mut self,
        args: [u64; 8],
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        use cellgov_ps3_abi::lv2::prx::get_module_list_option as opt;
        use cellgov_ps3_abi::lv2::syscall;

        let flags = args[0];
        let Some([p_info]) =
            self.narrow_u32_args(syscall::SYS_PRX_GET_MODULE_LIST, [("pInfo", args[1])])
        else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        if flags & opt::FLAG_FILL_LIST == 0 {
            return Lv2Dispatch::immediate(0);
        }
        if p_info == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        if p_info.checked_add(opt::TOUCHED_LEN).is_none() {
            self.log_invariant_break(
                "dispatch.prx_module_list_p_info_wraps",
                format_args!(
                    "sys_prx_get_module_list pInfo struct [p_info, p_info+{touched:#x}) wraps \
                     u32: pInfo={p_info:#010x}; returning CELL_EFAULT (struct does not fit in \
                     32-bit guest address space)",
                    touched = opt::TOUCHED_LEN
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let Some(declared_size) = read_be_u64(rt, u64::from(p_info)) else {
            self.log_invariant_break(
                "dispatch.prx_module_list_unreadable_pinfo",
                format_args!(
                    "sys_prx_get_module_list pInfo={p_info:#010x} size field unreadable; \
                     returning CELL_EFAULT"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        if !opt::ACCEPTED_SIZES.contains(&declared_size) {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let mut effects = Vec::new();
        let max_addr = p_info.wrapping_add(opt::MAX_OFFSET);
        let count_addr = p_info.wrapping_add(opt::COUNT_OFFSET);
        let idlist_ptr_addr = p_info.wrapping_add(opt::IDLIST_OFFSET);
        let Some(max) = read_be_u32(rt, u64::from(max_addr)) else {
            self.log_invariant_break(
                "dispatch.prx_module_list_unreadable_pinfo",
                format_args!(
                    "sys_prx_get_module_list pInfo={p_info:#010x} max field at \
                     {max_addr:#010x} unreadable; returning CELL_EFAULT"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let Some(idlist_ptr) = read_be_u32(rt, u64::from(idlist_ptr_addr)) else {
            self.log_invariant_break(
                "dispatch.prx_module_list_unreadable_pinfo",
                format_args!(
                    "sys_prx_get_module_list pInfo={p_info:#010x} idlist field at \
                     {idlist_ptr_addr:#010x} unreadable; returning CELL_EFAULT"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let mut count: u32 = 0;
        let mut wrapped_slot: Option<u32> = None;
        if idlist_ptr != 0 {
            for kid in self.state.prx_registry.ids() {
                if count >= max {
                    break;
                }
                let slot = count
                    .checked_mul(opt::ID_SIZE)
                    .and_then(|off| idlist_ptr.checked_add(off))
                    .filter(|s| s.checked_add(opt::ID_SIZE).is_some());
                let Some(slot) = slot else {
                    wrapped_slot = Some(count);
                    break;
                };
                effects.push(Effect::shared_write(
                    ByteRange::contiguous_u32(slot, opt::ID_SIZE),
                    WritePayload::from_slice(&kid.to_be_bytes()),
                    requester,
                    tick,
                ));
                count += 1;
            }
        }
        if let Some(index) = wrapped_slot {
            self.log_invariant_break(
                "dispatch.prx_module_list_idlist_slot_wraps",
                format_args!(
                    "sys_prx_get_module_list id slot {index} at idlist_ptr+{index}*{id_size} \
                     leaves the 32-bit guest address space: idlist_ptr={idlist_ptr:#010x}; the \
                     fill stops there and count reports the {index} slot(s) written",
                    id_size = opt::ID_SIZE
                ),
            );
        }
        effects.push(Effect::shared_write(
            ByteRange::contiguous_u32(count_addr, opt::COUNT_SIZE),
            WritePayload::from_slice(&count.to_be_bytes()),
            requester,
            tick,
        ));
        Lv2Dispatch::Immediate { code: 0, effects }
    }

    /// `_sys_prx_get_module_id_by_name` (496): the id of the loaded
    /// module whose module-info name is the string at `args[0]`.
    ///
    /// The call reads the low word of the name pointer
    /// (`lv2_prx_module_id_by_name`). It reads up to [`MODULE_NAME_MAX`]
    /// bytes or a NUL, whichever comes first. It ignores `flags` and the
    /// option pointer.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` for a null pointer or if neither a NUL-terminated name nor
    ///   [`MODULE_NAME_MAX`] bytes are readable.
    /// - `CELL_PRX_ERROR_UNKNOWN_MODULE`, sign-extended like every
    ///   error code, when no loaded module has the name.
    ///
    /// [`MODULE_NAME_MAX`]: cellgov_ps3_abi::lv2::prx::MODULE_NAME_MAX
    pub(in crate::host::dispatch_route) fn dispatch_prx_get_module_id_by_name(
        &mut self,
        args: [u64; 8],
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        use cellgov_ps3_abi::lv2::prx::{CELL_PRX_ERROR_UNKNOWN_MODULE, MODULE_NAME_MAX};

        let addr = args[0] & u64::from(u32::MAX);
        if addr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let name: Vec<u8> = match rt.read_committed_until(addr, MODULE_NAME_MAX, 0) {
            Some(prefix) => prefix.to_vec(),
            None => match rt.read_committed(addr, MODULE_NAME_MAX) {
                Some(bytes) => bytes.to_vec(),
                None => return Lv2Dispatch::immediate(errno::CELL_EINVAL.into()),
            },
        };
        let found = self.state.prx_registry.ids().find(|&id| {
            self.state
                .prx_registry
                .lookup_by_id(id)
                .is_some_and(|entry| {
                    let own = entry.name().as_bytes();
                    own[..own.len().min(MODULE_NAME_MAX)] == name[..]
                })
        });
        match found {
            Some(id) => Lv2Dispatch::immediate(u64::from(id)),
            None => Lv2Dispatch::immediate(cellgov_ps3_abi::lv2::prx::return_code(
                CELL_PRX_ERROR_UNKNOWN_MODULE,
            )),
        }
    }
}

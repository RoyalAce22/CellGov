//! `sys_rsx_context_attribute` (674) dispatch and package-id sub-handlers.

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::rsx::{control_register, display_buffer, package};
use cellgov_time::GuestTicks;

use crate::dispatch::Lv2Dispatch;
use crate::host::runtime::Lv2Runtime;
use crate::host::Lv2Host;

use super::state::RsxDisplayBuffer;

/// Flip-handler callback id. The high bit separates internal ids from guest package ids.
pub const PACKAGE_CELLGOV_SET_FLIP_HANDLER: u32 = 0x8000_0108;
/// CellGov-internal package id for the vblank-handler callback.
pub const PACKAGE_CELLGOV_SET_VBLANK_HANDLER: u32 = 0x8000_010C;
/// CellGov-internal package id for the user-handler callback.
pub const PACKAGE_CELLGOV_SET_USER_HANDLER: u32 = 0x8000_010D;

/// The gap of a flip that names no registered buffer.
///
/// The console keeps the old offset for such a buffer id, and CellGov flips to a slot.
///
/// Facts: `lv1.gpu.flips.buffer`.
const UNREGISTERED_BUFFER: Gap =
    Gap::not_modelled(System::Lv2, "a flip to a buffer that is not registered");

/// Whether the kernel has an arm for `package_id`.
///
/// [OFW-4.93 lv2_kernel a:0x80000000000E9DAC-0x80000000000E9F84] The handler sorts the package ids, and gives `CELL_EINVAL` for an id with no arm.
/// [OFW-4.93 lv2_kernel a:0x80000000000EA060-0x80000000000EA074] Id 0x400 has an arm, and id 0x107 has none.
const fn kernel_has_package(package_id: u32) -> bool {
    matches!(
        package_id,
        0x1..=0xB | 0x100..=0x106 | 0x108..=0x111 | 0x200..=0x20A | 0x300..=0x309 | 0x400
    )
}

impl Lv2Host {
    /// Applies a context attribute package.
    ///
    /// Handlers can update `Lv2Host` during dispatch. The runtime updates `RsxFlipState`
    /// when it applies the emitted flip effect.
    /// See `cellgov_core::runtime::Runtime::apply_lv2_effects`.
    /// Neither update rolls back if the runtime refuses a memory write from the same dispatch.
    /// The dispatcher checks the context before it selects a package handler.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` if there is no live context.
    /// - `CELL_EINVAL` if the context id differs from the live context id.
    /// - `CELL_EINVAL` if `SET_DISPLAY_BUFFER` names a slot outside the table.
    /// - `CELL_EINVAL` if the package id has no handler. The dispatcher records a break.
    /// - For `FLIP_STATUS`, see the errors on [`Self::sys_rsx_attribute_flip_status`].
    #[allow(
        clippy::too_many_arguments,
        reason = "Mirrors the syscall ABI surface (context_id + package_id + four \
                  payload words) plus the runtime view. Bundling payload words into \
                  a struct would obscure their per-package semantic interpretation \
                  at the dispatch site."
    )]
    pub(in crate::host) fn dispatch_sys_rsx_context_attribute(
        &mut self,
        context_id: u32,
        package_id: u32,
        a3: u64,
        a4: u64,
        a5: u64,
        _a6: u64,
        requester: UnitId,
        tick: GuestTicks,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        // A successful `sys_rsx_context_free` leaves the id valid.
        if !self.state.rsx_context.allocated || context_id != self.state.rsx_context.context_id {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        match package_id {
            package::FIFO_SETUP => self.sys_rsx_attribute_fifo_setup(a3, a4, requester, tick, rt),
            package::FLIP_MODE => {
                self.state.rsx_context.flip_mode = a4 as u32;
                Lv2Dispatch::immediate(0)
            }
            package::FLIP_BUFFER => self.sys_rsx_attribute_flip(a3, a4),
            package::FLIP_STATUS => {
                self.sys_rsx_attribute_flip_status(a3, a4, a5, requester, tick, rt)
            }
            package::SET_DISPLAY_BUFFER => self.sys_rsx_attribute_set_display_buffer(a3, a4, a5),
            PACKAGE_CELLGOV_SET_FLIP_HANDLER => {
                self.state.rsx_context.flip_handler_addr = a3 as u32;
                Lv2Dispatch::immediate(0)
            }
            PACKAGE_CELLGOV_SET_VBLANK_HANDLER => {
                self.state.rsx_context.vblank_handler_addr = a3 as u32;
                Lv2Dispatch::immediate(0)
            }
            PACKAGE_CELLGOV_SET_USER_HANDLER => {
                self.state.rsx_context.user_handler_addr = a3 as u32;
                Lv2Dispatch::immediate(0)
            }
            _ => self.sys_rsx_attribute_unknown(package_id),
        }
    }

    /// Emits control-slot writes only when both slots are guest-writable.
    fn sys_rsx_attribute_fifo_setup(
        &mut self,
        a3: u64,
        a4: u64,
        requester: UnitId,
        tick: GuestTicks,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        self.state.rsx_context.fifo_get = a3 as u32;
        self.state.rsx_context.fifo_put = a4 as u32;
        let ctx = &self.state.rsx_context;
        let (Some(put_addr), Some(get_addr)) = (
            ctx.control_slot(control_register::PUT_OFFSET),
            ctx.control_slot(control_register::GET_OFFSET),
        ) else {
            return Lv2Dispatch::immediate(0);
        };
        let put_writable = rt.writable(u64::from(put_addr), 4);
        let get_writable = rt.writable(u64::from(get_addr), 4);
        if !(put_writable && get_writable) {
            return Lv2Dispatch::immediate(0);
        }
        let now = tick;
        let effects = mmio_init_effects(
            [(put_addr, a4 as u32), (get_addr, a3 as u32)],
            requester,
            now,
        );
        Lv2Dispatch::Immediate { code: 0, effects }
    }

    /// Allows sparse display-buffer registration.
    ///
    /// The count tracks the highest registered index plus one. The sync-state hash
    /// includes slots that still hold their initial values.
    fn sys_rsx_attribute_set_display_buffer(&mut self, a3: u64, a4: u64, a5: u64) -> Lv2Dispatch {
        let id = (a3 & 0xFF) as usize;
        if id >= display_buffer::COUNT_MAX {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let width = (a4 >> 32) as u32;
        let height = a4 as u32;
        let pitch = (a5 >> 32) as u32;
        let offset = a5 as u32;
        self.state.rsx_context.display_buffers[id] = RsxDisplayBuffer {
            offset,
            pitch,
            width,
            height,
        };
        let next_count = (id as u32) + 1;
        if next_count > self.state.rsx_context.display_buffers_count {
            self.state.rsx_context.display_buffers_count = next_count;
        }
        Lv2Dispatch::immediate(0)
    }

    /// Emits [`Effect::RsxFlipRequest`] for the requested buffer.
    ///
    /// Bit 31 selects how the handler interprets the target:
    ///
    /// - Set: The low nibble is the queued index. An out-of-range index selects slot 0.
    /// - Clear: The target is a direct offset. An offset with no match selects slot 0.
    ///
    /// Both slot 0 fallbacks are CellGov's own. CellGov has one head, and flips
    /// it for each `head`. The console refuses a head above 1.
    ///
    /// Facts: `lv1.gpu.flips.head`, `lv2.rsx.attribute.flip_buffer_callers`.
    fn sys_rsx_attribute_flip(&mut self, head: u64, flip_target: u64) -> Lv2Dispatch {
        if head as u32 > 1 {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a flip on a head that the console lacks",
            ));
        }
        let buffer_index: u8 = if (flip_target & 0x8000_0000) != 0 {
            self.resolve_queued_flip_buffer_index((flip_target & 0x0F) as u8)
        } else {
            self.resolve_direct_flip_buffer_index(flip_target as u32)
        };
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![Effect::RsxFlipRequest { buffer_index }],
        }
    }

    /// Applies the mask and bits from libgcm's set and reset calls to one head's flip flags.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` if the head index is outside the block. CellGov records a break.
    ///   No capture shows the kernel's answer.
    /// - `CELL_EFAULT` if the handler cannot read the flags word.
    fn sys_rsx_attribute_flip_status(
        &mut self,
        head: u64,
        mask: u64,
        value: u64,
        requester: UnitId,
        tick: GuestTicks,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        use cellgov_ps3_abi::lv2::rsx::driver_info;
        let Some(head) = usize::try_from(head)
            .ok()
            .filter(|&h| h < driver_info::HEAD_COUNT)
        else {
            self.log_invariant_break(
                "dispatch.sys_rsx_context_attribute_flip_status_head_out_of_range",
                format_args!(
                    "FLIP_STATUS head {head:#x} names no head of the driver-info block \
                     ({count} heads); returning CELL_EINVAL",
                    count = driver_info::HEAD_COUNT,
                ),
            );
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a flip status for a head outside the driver info block",
            ));
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        let addr = self.state.rsx_context.driver_info_addr
            + (driver_info::HEAD_FLIP_FLAGS_OFFSET + head * driver_info::HEAD_STRIDE) as u32;
        let Some(word) = crate::host::guest_struct::read_be_u32(rt, u64::from(addr)) else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let next = (word & mask as u32) | value as u32;
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![Effect::shared_write(
                cellgov_mem::ByteRange::contiguous_u32(addr, 4),
                WritePayload::from_slice(&next.to_be_bytes()),
                requester,
                tick,
            )],
        }
    }

    fn resolve_queued_flip_buffer_index(&mut self, nibble: u8) -> u8 {
        if (nibble as usize) < display_buffer::COUNT_MAX {
            if u32::from(nibble) >= self.state.rsx_context.display_buffers_count {
                self.assume(UNREGISTERED_BUFFER);
            }
            return nibble;
        }
        self.log_invariant_break(
            "dispatch.sys_rsx_context_attribute_flip_queued_nibble_out_of_range",
            format_args!(
                "FLIP_BUFFER queued path: low-nibble buffer index {nibble} \
                 is out of range (COUNT_MAX={cap}); falling back to \
                 buffer_index=0. No firmware caller can produce this -- gcm \
                 masks the id to three bits -- so what the kernel does with \
                 it is unknown.",
                cap = display_buffer::COUNT_MAX,
            ),
        );
        self.assume(UNREGISTERED_BUFFER);
        0
    }

    /// Resolves duplicate offsets to the lowest matching slot.
    fn resolve_direct_flip_buffer_index(&mut self, target_offset: u32) -> u8 {
        let count = self.state.rsx_context.display_buffers_count as usize;
        for (i, slot) in self.state.rsx_context.display_buffers[..count]
            .iter()
            .enumerate()
        {
            if slot.offset == target_offset {
                return i as u8;
            }
        }
        self.log_invariant_break(
            "dispatch.sys_rsx_context_attribute_flip_direct_no_buffer_match",
            format_args!(
                "FLIP_BUFFER direct path: no display_buffers[i].offset == \
                 0x{target_offset:08x} for i in 0..{count}; falling back to \
                 buffer_index=0",
            ),
        );
        self.assume(UNREGISTERED_BUFFER);
        0
    }

    /// Returns `CELL_EINVAL` in place of package behavior that CellGov does not implement.
    /// The kernel gives the same error for an id for which [`kernel_has_package`] is false.
    ///
    /// Facts: `lv2.rsx.attribute.unsupported_cursor`, `lv2.rsx.attribute.unsupported_tile`.
    fn sys_rsx_attribute_unknown(&mut self, package_id: u32) -> Lv2Dispatch {
        self.log_invariant_break(
            "dispatch.sys_rsx_context_attribute_unsupported_package",
            format_args!(
                "sys_rsx_context_attribute package_id {package_id:#x} not yet wired; \
                 returning CELL_EINVAL. Honest not-implemented, not an \
                 internal-invariant violation."
            ),
        );
        if kernel_has_package(package_id) {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "this package of an RSX context attribute",
            ));
        }
        Lv2Dispatch::immediate(errno::CELL_EINVAL.into())
    }
}

/// Emits FIFO control writes in put-then-get order.
///
/// The emitter is the unit that requested FIFO setup. The commit pipeline
/// uses it to identify the unit whose reservations survive these writes.
fn mmio_init_effects(slots: [(u32, u32); 2], requester: UnitId, now: GuestTicks) -> Vec<Effect> {
    let make = |addr: u32, value: u32| {
        let range = ByteRange::new(GuestAddr::new(addr as u64), 4)
            .expect("MMIO control-register address + 4 fits in u64");
        Effect::shared_write(
            range,
            WritePayload::from_slice(&value.to_be_bytes()),
            requester,
            now,
        )
    };
    slots
        .into_iter()
        .map(|(addr, value)| make(addr, value))
        .collect()
}

#[cfg(test)]
#[path = "tests/attribute_tests.rs"]
mod tests;

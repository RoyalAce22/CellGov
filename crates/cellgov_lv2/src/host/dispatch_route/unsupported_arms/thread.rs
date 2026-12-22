//! `sys_ppu_thread` priority arms.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::ppu_thread::{
    PPU_THREAD_PRIORITY_MAX, PPU_THREAD_PRIORITY_MAX_ROOT, PPU_THREAD_PRIORITY_MIN,
    PPU_THREAD_PRIORITY_MIN_ROOT,
};
use cellgov_time::GuestTicks;

use crate::dispatch::Lv2Dispatch;
use crate::host::Lv2Host;

impl Lv2Host {
    /// Writes the target thread's priority to `*priop`.
    ///
    /// The ID lookup precedes pointer validation (`lv2_ppu_thread_answers`).
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` if `thread_id` names no thread.
    /// - `CELL_EFAULT` if `priop` is null or has any of bits 32 through 63 set
    ///   (`lv2_arg_high_bits`). This error leaves memory unchanged.
    pub(in crate::host::dispatch_route) fn dispatch_ppu_thread_get_priority(
        &mut self,
        args: [u64; 8],
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(thread) = self
            .state
            .ppu_threads
            .get(crate::ppu_thread::PpuThreadId::new(args[0]))
        else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        let priop = match u32::try_from(args[1]) {
            Ok(0) | Err(_) => return Lv2Dispatch::immediate(errno::CELL_EFAULT.into()),
            Ok(priop) => priop,
        };
        let write = Effect::shared_write(
            ByteRange::contiguous_u32(priop, 4),
            WritePayload::from_slice(&thread.attrs.priority.to_be_bytes()),
            requester,
            tick,
        );
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![write],
        }
    }

    /// Sets the thread priority. The new priority applies from the next step on.
    ///
    /// Priority 0 is highest in the ordinary range of 0 through 3071. A caller with debug or
    /// root privileges may use -512 through 3199
    /// (`lv2_ppu_thread_priority_bounds`, `lv2_ppu_thread_priority_ceiling`).
    /// [`Lv2Host::low_i32_args`] reads `prio` from the low word.
    ///
    /// # Errors
    ///
    /// In check order (`lv2_ppu_thread_answers`):
    ///
    /// - `CELL_EINVAL` if `prio` is outside the caller's range.
    /// - `CELL_ESRCH` if `thread_id` names no thread.
    pub(in crate::host::dispatch_route) fn dispatch_ppu_thread_set_priority(
        &mut self,
        args: [u64; 8],
        requester: UnitId,
    ) -> Lv2Dispatch {
        let [prio] = Self::low_i32_args([args[1]]);
        let window = if self.privilege_of(requester).debug_or_root() {
            PPU_THREAD_PRIORITY_MIN_ROOT..=PPU_THREAD_PRIORITY_MAX_ROOT
        } else {
            PPU_THREAD_PRIORITY_MIN..=PPU_THREAD_PRIORITY_MAX
        };
        if !window.contains(&prio) {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let id = crate::ppu_thread::PpuThreadId::new(args[0]);
        let Some(mut thread) = self.state.ppu_threads.get_mut(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        thread.attrs.priority = prio as u32;
        Lv2Dispatch::immediate(0)
    }
}

#[cfg(test)]
#[path = "../../tests/ppu_thread_priority_tests.rs"]
mod ppu_thread_priority_tests;

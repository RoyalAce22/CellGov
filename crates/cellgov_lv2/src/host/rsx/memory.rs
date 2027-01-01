//! `sys_rsx_memory_allocate` (668) and `sys_rsx_memory_free` (669).

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::Lv2Dispatch;
use crate::host::Lv2Host;
use cellgov_time::GuestTicks;

impl Lv2Host {
    /// Allocates RSX memory and writes a big-endian `u32` handle and `u64` address.
    /// The bump allocator is CellGov's own.
    ///
    /// `amounts` holds the arguments after the size. The console refuses some of their values
    /// with `CELL_ENOMEM` (`lv2_rsx_memory_limits`). CellGov accepts each value.
    ///
    /// # Errors
    ///
    /// `CELL_ENOMEM` for these requests:
    ///
    /// - A zero size.
    /// - A size that would wrap the cursor.
    /// - A range beyond [`Lv2Host::SYS_RSX_MEM_END`].
    pub(in crate::host) fn dispatch_sys_rsx_memory_allocate(
        &mut self,
        mem_handle_ptr: u32,
        mem_addr_ptr: u32,
        size: u32,
        amounts: [u64; 4],
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if size == 0 {
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        }
        let Some(end) = self.state.rsx_mem_alloc_ptr.checked_add(size) else {
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        };
        if end > Self::SYS_RSX_MEM_END {
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        }

        if amounts != [0; 4] {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the resource amounts of an RSX memory allocation",
            ));
        }
        let handle = self.state.rsx_mem_handle_counter;
        let addr = self.state.rsx_mem_alloc_ptr;
        self.state.rsx_mem_alloc_ptr = end;
        self.state.rsx_mem_handle_counter = handle.wrapping_add(1);
        self.state.rsx_context.pending_mem_addr = addr;

        let handle_write = Effect::shared_write(
            ByteRange::contiguous_u32(mem_handle_ptr, 4),
            WritePayload::from_slice(&handle.to_be_bytes()),
            requester,
            tick,
        );
        let addr_write = Effect::shared_write(
            ByteRange::contiguous_u32(mem_addr_ptr, 8),
            WritePayload::from_slice(&(addr as u64).to_be_bytes()),
            requester,
            tick,
        );

        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![handle_write, addr_write],
        }
    }

    /// Checks the handle and leaves the allocation in place.
    ///
    /// # Errors
    ///
    /// `CELL_EINVAL` if the handle is zero or is outside the allocated range.
    ///
    /// Source: `lv2_rsx_answers`.
    pub(in crate::host) fn dispatch_sys_rsx_memory_free(&mut self, mem_handle: u32) -> Lv2Dispatch {
        if mem_handle == 0 || mem_handle >= self.state.rsx_mem_handle_counter {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        self.log_invariant_break(
            "dispatch.sys_rsx_memory_free_noop",
            format_args!("sys_rsx_memory_free is a no-op against the bump allocator"),
        );
        Lv2Dispatch::immediate(0)
    }
}

#[cfg(test)]
#[path = "tests/memory_tests.rs"]
mod tests;

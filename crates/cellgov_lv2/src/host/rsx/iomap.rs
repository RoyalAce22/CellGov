//! `sys_rsx_context_iomap` (672) dispatch.

use cellgov_ps3_abi::hw::address_space::{PS3_RSX_BASE, PS3_RSX_IOMAP_SIZE};
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::rsx::iomap;

use crate::dispatch::Lv2Dispatch;
use crate::host::Lv2Host;

impl Lv2Host {
    /// Records the I/O address to effective address mapping for the fixed RSX context ID.
    ///
    /// A second call replaces the first mapping.
    ///
    /// # Errors
    ///
    /// `CELL_EINVAL` for these requests:
    ///
    /// - An invalid context id.
    /// - A zero size.
    /// - An address or size that is not a multiple of 1 MiB.
    /// - An effective address range that crosses into [`PS3_RSX_BASE`].
    /// - An I/O range beyond the context's mapping region. This error records a break.
    pub(in crate::host) fn dispatch_sys_rsx_context_iomap(
        &mut self,
        context_id: u32,
        io: u32,
        ea: u32,
        size: u32,
        _flags: u64,
    ) -> Lv2Dispatch {
        if context_id != iomap::CONTEXT_ID {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if size == 0
            || (io & iomap::ALIGN_MASK) != 0
            || (ea & iomap::ALIGN_MASK) != 0
            || (size & iomap::ALIGN_MASK) != 0
        {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        // The effective address range stays in main storage. Use u64 so an end
        // past the 32-bit range cannot wrap into main storage.
        if u64::from(ea) + u64::from(size) > PS3_RSX_BASE {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        const BAKED_IOMAP_SIZE: u64 = PS3_RSX_IOMAP_SIZE as u64;
        if u64::from(io) + u64::from(size) > BAKED_IOMAP_SIZE {
            self.log_invariant_break(
                "dispatch.sys_rsx_context_iomap_oversized",
                format_args!(
                    "sys_rsx_context_iomap io={io:#x}+size={size:#x} exceeds baked \
                     region {BAKED_IOMAP_SIZE:#x}; returning CELL_EINVAL"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        self.state.rsx_context.iomap_io = io;
        self.state.rsx_context.iomap_ea = ea;
        self.state.rsx_context.iomap_size = size;
        Lv2Dispatch::immediate(errno::CELL_OK.into())
    }
}

#[cfg(test)]
#[path = "tests/iomap_tests.rs"]
mod tests;

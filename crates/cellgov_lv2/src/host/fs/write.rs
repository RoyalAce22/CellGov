//! Dispatches `sys_fs_write` for the read-only file model. See `lv2_fs_answers` for the console results.

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;

use super::ptr::out_ptr_writable;
use crate::dispatch::Lv2Dispatch;
use crate::host::{Lv2Host, Lv2Runtime};

impl Lv2Host {
    /// Queues an eight-byte zero write after `nwrite_ptr` passes validation.
    /// The pointer must be nonzero and eight-byte aligned, and the range must be writable.
    /// If `buf_ptr` is non-null and `fd` names an open file, a zero-length write succeeds.
    ///
    /// # Errors
    ///
    /// In precedence order:
    ///
    /// 1. `CELL_EFAULT` if `nwrite_ptr` is null, misaligned, or unwritable. This refusal emits no write.
    /// 2. `CELL_EFAULT` if `buf_ptr` is null.
    /// 3. `CELL_EBADF` if `fd` does not name an open file, even for a zero-length write.
    /// 4. `CELL_EBADF` if the write size is nonzero. A nonzero write to a
    ///    [`super::flags::FS_TTY_SINK_PATHS`] file also returns this error.
    pub(in crate::host) fn dispatch_fs_write(
        &mut self,
        fd: u32,
        buf_ptr: u32,
        size: u64,
        nwrite_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        if !out_ptr_writable(rt, nwrite_ptr, 8, 8) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let nwrite_zero = Effect::shared_write(
            ByteRange::contiguous_u32(nwrite_ptr, 8),
            WritePayload::from_slice(&0u64.to_be_bytes()),
            requester,
            rt.current_tick(),
        );
        if buf_ptr == 0 {
            return Lv2Dispatch::Immediate {
                code: errno::CELL_EFAULT.into(),
                effects: vec![nwrite_zero],
            };
        }
        if self.fs_store().fstat(fd).is_err() {
            return Lv2Dispatch::Immediate {
                code: errno::CELL_EBADF.into(),
                effects: vec![nwrite_zero],
            };
        }
        if size == 0 {
            return Lv2Dispatch::Immediate {
                code: 0,
                effects: vec![nwrite_zero],
            };
        }
        if self
            .fs_store()
            .fd_path(fd)
            .is_some_and(|path| super::flags::FS_TTY_SINK_PATHS.contains(&path))
        {
            self.log_invariant_break(
                "dispatch.fs_write.tty_sink_write_dropped",
                format_args!(
                    "sys_fs_write(fd={fd}, size={size:#x}): the fd was opened with write \
                     flags on a TTY-sink path, and no write path carries its bytes; \
                     returning CELL_EBADF"
                ),
            );
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a write to a file that takes console text",
            ));
        }
        Lv2Dispatch::Immediate {
            code: errno::CELL_EBADF.into(),
            effects: vec![nwrite_zero],
        }
    }
}

#[cfg(test)]
#[path = "tests/write_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/tty_sink_write_tests.rs"]
mod tty_sink_tests;

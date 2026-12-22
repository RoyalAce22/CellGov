//! `sys_fs_close` host dispatch.

use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::Lv2Dispatch;
use crate::fs_store::FsError;
use crate::host::Lv2Host;

impl Lv2Host {
    /// Releases a file descriptor without decrementing the kernel's file-object count.
    /// The `lv2_process_object_counts` capture records the same count before and after close.
    ///
    /// # Errors
    ///
    /// - `CELL_EBADF` if the file table lacks the descriptor. Directory descriptors belong to a separate table.
    /// - `CELL_EFAULT` if the file store returns an unexpected error. This is an invariant break.
    pub(in crate::host) fn dispatch_fs_close(&mut self, fd: u32) -> Lv2Dispatch {
        match self.fs_store_mut().close_fd(fd) {
            Ok(()) => Lv2Dispatch::immediate(0),
            Err(FsError::UnknownFd) => Lv2Dispatch::immediate(errno::CELL_EBADF.into()),
            Err(other) => {
                self.record_invariant_break(
                    "dispatch.fs_close.unexpected_fs_error",
                    format_args!(
                        "FsStore::close_fd returned {other:?} for fd={fd:#x}; \
                         contract violated"
                    ),
                );
                Lv2Dispatch::immediate(errno::CELL_EFAULT.into())
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/close_tests.rs"]
mod tests;

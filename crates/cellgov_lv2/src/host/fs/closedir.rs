//! `sys_fs_closedir` host dispatch.

use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::Lv2Dispatch;
use crate::fs_store::FsError;
use crate::host::Lv2Host;

impl Lv2Host {
    /// Releases a directory descriptor and its listing snapshot.
    ///
    /// # Errors
    ///
    /// - `CELL_EBADF` if the directory table lacks the descriptor. File descriptors belong to a separate table.
    /// - `CELL_EFAULT` if the filesystem store returns an unexpected error.
    pub(in crate::host) fn dispatch_fs_closedir(&mut self, fd: u32) -> Lv2Dispatch {
        match self.fs_store_mut().close_dir(fd) {
            Ok(()) => Lv2Dispatch::immediate(0),
            Err(FsError::UnknownDir) => Lv2Dispatch::immediate(errno::CELL_EBADF.into()),
            Err(other) => {
                self.record_invariant_break(
                    "dispatch.fs_closedir.unexpected_fs_error",
                    format_args!(
                        "FsStore::close_dir returned {other:?} for fd={fd:#x}; \
                         contract violated"
                    ),
                );
                Lv2Dispatch::immediate(errno::CELL_EFAULT.into())
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/closedir_tests.rs"]
mod tests;

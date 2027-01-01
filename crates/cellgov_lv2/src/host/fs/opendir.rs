//! `sys_fs_opendir` host dispatch.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::Lv2Dispatch;
use crate::fs_store::{DirEntry, FsError};
use crate::host::{Lv2Host, Lv2Runtime};

use super::mount::DirMountResolution;
use super::path::{read_path_bytes, unmounted_answer, PATH_TEXT};
use super::ptr::out_ptr_writable;
use cellgov_time::GuestTicks;

impl Lv2Host {
    /// Opens a snapshot of a mounted directory.
    /// Each mounted root that contains the directory contributes entries.
    /// If several roots contain the same name, the earliest root supplies that entry.
    /// The listing starts with `.` and `..`, then uses UTF-8 byte order.
    /// The byte order is CellGov's choice, because a host directory keeps no creation order.
    ///
    /// # Errors
    ///
    /// In precedence order:
    ///
    /// 1. `CELL_EFAULT` if the descriptor output pointer is null, misaligned or unwritable.
    /// 2. Path read failures:
    ///    - `CELL_EFAULT` if the runtime cannot read the path.
    ///    - `CELL_ENAMETOOLONG` if the path or one component exceeds its length limit.
    /// 3. `CELL_ENOENT` if the path is invalid UTF-8.
    /// 4. [`unmounted_answer`] supplies the error if no mount matches.
    /// 5. Host lookup failures:
    ///    - `CELL_ENOTDIR` if the first matching path names a file.
    ///    - `CELL_ENOENT` if the directory is absent.
    ///    - `CELL_EACCES` for path traversal or a host permission error.
    ///    - `CELL_EIO` for other host lookup errors.
    /// 6. `CELL_EMFILE` if the allocator has no descriptors left.
    ///
    /// Facts: `lv2.fs.directory_entry_order`.
    pub(in crate::host) fn dispatch_fs_opendir(
        &mut self,
        path_ptr: u32,
        fd_out_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if !out_ptr_writable(rt, fd_out_ptr, 4, 4) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }

        let path_bytes_owned = match read_path_bytes(rt, path_ptr) {
            Ok(b) => b,
            Err(err) => {
                return Lv2Dispatch::immediate(err.into());
            }
        };

        let path = match std::str::from_utf8(&path_bytes_owned) {
            Ok(s) => s,
            Err(_) => {
                self.assume(PATH_TEXT);
                return Lv2Dispatch::immediate(errno::CELL_ENOENT.into());
            }
        };

        let path_owned = path.to_string();
        let entries = match self.try_mount_resolve_dir(&path_owned) {
            DirMountResolution::Snapshot(e) => {
                if e.len() > 1 {
                    self.assume(Gap::not_modelled(
                        System::Lv2,
                        "the order of the entries of a directory",
                    ));
                }
                e
            }
            DirMountResolution::Failed(err) => {
                return Lv2Dispatch::immediate(err.into());
            }
            DirMountResolution::Unmounted => {
                return Lv2Dispatch::immediate(unmounted_answer(&path_owned).into());
            }
        };

        let listing = [".", ".."]
            .into_iter()
            .map(|name| DirEntry {
                name: name.to_string(),
                is_directory: true,
            })
            .chain(entries)
            .collect();
        match self.fs_store_mut().open_dir(listing) {
            Ok(fd) => {
                self.fs_fd_count_inc();
                self.immediate_write_u32(fd, fd_out_ptr, requester, tick)
            }
            Err(FsError::FdExhausted) => Lv2Dispatch::immediate(errno::CELL_EMFILE.into()),
            Err(other) => {
                self.record_invariant_break(
                    "dispatch.fs_opendir.unexpected_fs_error",
                    format_args!(
                        "FsStore::open_dir returned {other:?} for {path_owned:?}; \
                         contract violated"
                    ),
                );
                Lv2Dispatch::immediate(errno::CELL_EFAULT.into())
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/opendir_tests.rs"]
mod tests;

//! `sys_fs_open` host dispatch.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::fs::CELL_FS_O_CREAT;

use crate::dispatch::Lv2Dispatch;
use crate::fs_store::FsError;
use crate::host::{Lv2Host, Lv2Runtime};

use super::flags::{needs_writable_mount, validate_open_flags};
use super::mount::MountResolution;
use super::path::{read_path_bytes, unmounted_answer, PATH_TEXT};
use super::ptr::out_ptr_writable;
use cellgov_time::GuestTicks;

impl Lv2Host {
    /// Opens a file from the manifest or the mount table.
    /// If the mount table finds the file, the file store caches it.
    /// See [`super::flags::FS_TTY_SINK_PATHS`] for write flags.
    ///
    /// # Errors
    ///
    /// In precedence order:
    ///
    /// 1. `CELL_EFAULT` if the descriptor output pointer is invalid or misaligned.
    /// 2. Check the path bytes.
    ///    - `CELL_EFAULT` if the call cannot read the path.
    ///    - `CELL_ENAMETOOLONG` if the path or a path component exceeds its limit.
    /// 3. `CELL_ENOENT` if the path is invalid UTF-8.
    /// 4. If the file exists, the call checks flags before it allocates a descriptor.
    ///    Paths in [`super::flags::FS_TTY_SINK_PATHS`] skip the flag checks.
    ///    - `CELL_EEXIST` for exclusive creation.
    ///    - `CELL_EROFS` for unsupported write flags.
    ///    - `CELL_EMFILE` if the allocator has no descriptors left.
    /// 5. If the file lookup fails, the error depends on the mount.
    ///    - `CELL_ENOENT` if the file is absent.
    ///    - [`unmounted_answer`] supplies the error if no mount matches.
    ///    - `CELL_EACCES` for path traversal or a host permission error.
    ///    - `CELL_EIO` for other host lookup errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "request payload plus the dispatch tick"
    )]
    pub(in crate::host) fn dispatch_fs_open(
        &mut self,
        path_ptr: u32,
        flags: u32,
        fd_out_ptr: u32,
        _mode: u32,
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

        let Ok(p) = std::str::from_utf8(&path_bytes_owned) else {
            self.assume(PATH_TEXT);
            return Lv2Dispatch::immediate(errno::CELL_ENOENT.into());
        };

        let flag_err = validate_open_flags(flags, p);

        // Defer flag errors until the lookup confirms that the file exists.
        if self.fs_store().has_path(p) {
            if let Some(err) = flag_err {
                return self.refused_open(err, flags, p);
            }
            return self.open_existing_blob(p, fd_out_ptr, requester, tick);
        }

        match self.try_mount_resolve_and_cache(p) {
            MountResolution::Cached => {
                if let Some(err) = flag_err {
                    return self.refused_open(err, flags, p);
                }
                self.open_existing_blob(p, fd_out_ptr, requester, tick)
            }
            MountResolution::Failed(err) => self.refused_open(err, flags, p),
            MountResolution::Unmounted => self.refused_open(unmounted_answer(p), flags, p),
        }
    }

    /// The refusal `err` of an open of `path`. It is a stub where the console
    /// can write the file, or make it.
    fn refused_open(&mut self, err: errno::Lv2ErrCode, flags: u32, path: &str) -> Lv2Dispatch {
        let assumed =
            err == errno::CELL_EROFS || err == errno::CELL_ENOENT && flags & CELL_FS_O_CREAT != 0;
        if assumed && needs_writable_mount(flags, path) {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a file that a program writes",
            ));
        }
        Lv2Dispatch::immediate(err.into())
    }

    /// Allocates a descriptor for a path already in the file store.
    ///
    /// Call after the file store confirms that it holds `path`.
    fn open_existing_blob(
        &mut self,
        path: &str,
        fd_out_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        match self.fs_store_mut().open_fd(path) {
            Ok(fd) => {
                self.fs_fd_count_inc();
                self.immediate_write_u32(fd, fd_out_ptr, requester, tick)
            }
            Err(FsError::FdExhausted) => Lv2Dispatch::immediate(errno::CELL_EMFILE.into()),
            Err(other) => {
                self.record_invariant_break(
                    "dispatch.fs_open.path_table_vs_fd_allocator_drift",
                    format_args!(
                        "FsStore::open_fd returned {other:?} for {path:?} \
                         after has_path was true; the path table and \
                         fd allocator disagree about the same path"
                    ),
                );
                Lv2Dispatch::immediate(errno::CELL_EFAULT.into())
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/open_tests.rs"]
mod tests;

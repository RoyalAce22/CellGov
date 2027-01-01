//! `sys_fs_fstat` and `sys_fs_stat` host dispatch.

use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::Lv2Dispatch;
use crate::fs_store::FsError;
use crate::host::{Lv2Host, Lv2Runtime};

use super::mount::MountResolution;
use super::path::{read_path_bytes, PATH_TEXT};
use super::stat_layout::{
    block_size_of, cell_fs_stat_write, is_stat_ptr_writable, CELL_FS_S_IFDIR_R_ONLY_MODE,
    CELL_FS_S_IFREG_R_ONLY_MODE, FILE_ATTRIBUTES,
};

impl Lv2Host {
    /// Writes a regular-file record for an open descriptor. See [`cell_fs_stat_write`] for the record format.
    ///
    /// # Errors
    ///
    /// In precedence order:
    ///
    /// 1. `CELL_EFAULT` if the output pointer cannot receive an aligned 52-byte record.
    /// 2. `CELL_EBADF` if `fd` names no open descriptor.
    pub(in crate::host) fn dispatch_fs_fstat(
        &mut self,
        fd: u32,
        stat_out_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        if !is_stat_ptr_writable(rt, stat_out_ptr) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let stat = match self.fs_store().fstat(fd) {
            Ok(s) => s,
            Err(FsError::UnknownFd) => {
                return Lv2Dispatch::immediate(errno::CELL_EBADF.into());
            }
            Err(other) => {
                self.record_invariant_break(
                    "dispatch.fs_fstat.unexpected_fs_error",
                    format_args!(
                        "FsStore::fstat returned {other:?} for fd={fd:#x}; \
                         contract violated"
                    ),
                );
                return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
            }
        };
        self.assume(FILE_ATTRIBUTES);
        let blksize = block_size_of(self.fs_store().fd_path(fd).unwrap_or_default());
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![cell_fs_stat_write(
                CELL_FS_S_IFREG_R_ONLY_MODE,
                stat.size,
                blksize,
                stat_out_ptr,
                requester,
                rt.current_tick(),
            )],
        }
    }

    /// Writes a file or directory record for a path.
    /// A directory reports a size of one block of its device (`lv2_fs_answers`, `lv2_fs_blksize`).
    ///
    /// # Errors
    ///
    /// In precedence order:
    ///
    /// 1. `CELL_EFAULT` if the output pointer cannot receive an aligned 52-byte record.
    /// 2. Read the path:
    ///    - `CELL_EFAULT` if the path is unreadable.
    ///    - `CELL_ENAMETOOLONG` if the path or a component exceeds its limit.
    /// 3. `CELL_ENOENT` if the path is invalid UTF-8.
    /// 4. Resolve the path:
    ///    - `CELL_ENOENT` if the lookup finds no entry.
    ///    - `CELL_EACCES` for path traversal or a host permission error.
    ///    - `CELL_EIO` for other host lookup errors.
    pub(in crate::host) fn dispatch_fs_stat(
        &mut self,
        path_ptr: u32,
        stat_out_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        if !is_stat_ptr_writable(rt, stat_out_ptr) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let path_bytes_owned = match read_path_bytes(rt, path_ptr) {
            Ok(b) => b,
            Err(err) => {
                return Lv2Dispatch::immediate(err.into());
            }
        };
        let path_str = match std::str::from_utf8(&path_bytes_owned) {
            Ok(s) => s,
            Err(_) => {
                self.assume(PATH_TEXT);
                return Lv2Dispatch::immediate(errno::CELL_ENOENT.into());
            }
        };
        let blksize = block_size_of(path_str);
        let stat = match self.fs_store().stat_path(path_str) {
            Ok(s) => s,
            Err(FsError::UnknownPath) => {
                let path_owned = path_str.to_string();
                if self.mount_holds_directory(&path_owned) {
                    self.assume(FILE_ATTRIBUTES);
                    return Lv2Dispatch::Immediate {
                        code: 0,
                        effects: vec![cell_fs_stat_write(
                            CELL_FS_S_IFDIR_R_ONLY_MODE,
                            blksize,
                            blksize,
                            stat_out_ptr,
                            requester,
                            rt.current_tick(),
                        )],
                    };
                }
                match self.try_mount_resolve_and_cache(&path_owned) {
                    MountResolution::Cached => match self.fs_store().stat_path(&path_owned) {
                        Ok(s) => s,
                        Err(other) => {
                            self.record_invariant_break(
                                "dispatch.fs_stat.post_cache_stat_failed",
                                format_args!(
                                    "stat_path returned {other:?} for {path_owned:?} \
                                     after caching; contract violated"
                                ),
                            );
                            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
                        }
                    },
                    MountResolution::Failed(err) => {
                        return Lv2Dispatch::immediate(err.into());
                    }
                    MountResolution::Unmounted => {
                        return Lv2Dispatch::immediate(errno::CELL_ENOENT.into());
                    }
                }
            }
            Err(other) => {
                self.record_invariant_break(
                    "dispatch.fs_stat.unexpected_fs_error",
                    format_args!(
                        "FsStore::stat_path returned {other:?} for {path_str:?}; \
                         contract violated"
                    ),
                );
                return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
            }
        };
        self.assume(FILE_ATTRIBUTES);
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![cell_fs_stat_write(
                CELL_FS_S_IFREG_R_ONLY_MODE,
                stat.size,
                blksize,
                stat_out_ptr,
                requester,
                rt.current_tick(),
            )],
        }
    }
}

#[cfg(test)]
#[path = "tests/stat_tests.rs"]
mod tests;

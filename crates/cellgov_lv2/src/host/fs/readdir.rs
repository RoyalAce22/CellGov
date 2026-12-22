//! `sys_fs_readdir` host dispatch.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::fs::{
    CELL_FS_DIRENT_SIZE, CELL_FS_MAX_FS_FILE_NAME_LENGTH, CELL_FS_TYPE_DIRECTORY,
    CELL_FS_TYPE_REGULAR,
};

use crate::dispatch::Lv2Dispatch;
use crate::fs_store::{DirEntry, FsError};
use crate::host::{Lv2Host, Lv2Runtime};

use super::ptr::out_ptr_writable;

impl Lv2Host {
    /// Writes the next entry from the directory snapshot.
    /// For an entry, the call writes a byte count of 258.
    /// At end of directory the call writes a zeroed `CellFsDirent` and a zero byte count.
    ///
    /// # Errors
    ///
    /// In precedence order:
    ///
    /// 1. `CELL_EFAULT` if the count pointer is null or does not allow an aligned 8-byte write.
    /// 2. `CELL_EFAULT` if the entry pointer is null or does not allow a 258-byte write.
    /// 3. `CELL_EBADF` if the directory descriptor is unknown.
    /// 4. `CELL_EFAULT` for an unexpected `FsStore::read_dir_entry` error when debug assertions are disabled.
    ///
    /// # Panics
    ///
    /// Panics on an unexpected `FsStore::read_dir_entry` error when debug assertions are enabled.
    pub(in crate::host) fn dispatch_fs_readdir(
        &mut self,
        fd: u32,
        dirent_out_ptr: u32,
        nread_out_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        if !out_ptr_writable(rt, nread_out_ptr, 8, 8) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        // `CellFsDirent` requires only byte alignment.
        if !out_ptr_writable(rt, dirent_out_ptr, CELL_FS_DIRENT_SIZE as usize, 1) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }

        let entry = match self.fs_store_mut().read_dir_entry(fd) {
            Ok(e) => e,
            Err(FsError::UnknownDir) => {
                return Lv2Dispatch::immediate(errno::CELL_EBADF.into());
            }
            Err(other) => {
                self.record_invariant_break(
                    "dispatch.fs_readdir.unexpected_fs_error",
                    format_args!(
                        "FsStore::read_dir_entry returned {other:?} for fd={fd:#x}; \
                         contract violated"
                    ),
                );
                return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
            }
        };

        let (dirent_bytes, nread) = match entry {
            Some(e) => (build_dirent(&e), CELL_FS_DIRENT_SIZE),
            None => (vec![0u8; CELL_FS_DIRENT_SIZE as usize], 0),
        };

        let tick = rt.current_tick();
        let dirent_write = Effect::shared_write(
            ByteRange::contiguous_u32(dirent_out_ptr, CELL_FS_DIRENT_SIZE as u32),
            WritePayload::from_slice(&dirent_bytes),
            requester,
            tick,
        );
        let nread_write = Effect::shared_write(
            ByteRange::contiguous_u32(nread_out_ptr, 8),
            WritePayload::from_slice(&nread.to_be_bytes()),
            requester,
            tick,
        );
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![dirent_write, nread_write],
        }
    }
}

/// Truncates names at the byte limit, even within a UTF-8 character.
fn build_dirent(entry: &DirEntry) -> Vec<u8> {
    let mut buf = vec![0u8; CELL_FS_DIRENT_SIZE as usize];
    let d_type = if entry.is_directory {
        CELL_FS_TYPE_DIRECTORY
    } else {
        CELL_FS_TYPE_REGULAR
    };
    buf[0] = d_type;
    let max_name = CELL_FS_MAX_FS_FILE_NAME_LENGTH as usize;
    let name_bytes = entry.name.as_bytes();
    let n = name_bytes.len().min(max_name);
    buf[1] = n as u8;
    buf[2..2 + n].copy_from_slice(&name_bytes[..n]);
    buf
}

#[cfg(test)]
#[path = "tests/readdir_tests.rs"]
mod tests;

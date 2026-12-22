//! `sys_fs_lseek` host dispatch.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::Lv2Dispatch;
use crate::fs_store::{FsError, SeekWhence};
use crate::host::{Lv2Host, Lv2Runtime};

use super::ptr::out_ptr_writable;

impl Lv2Host {
    /// Writes the resulting absolute file offset to `pos_out_ptr` as a big-endian `u64`.
    ///
    /// # Errors
    ///
    /// In precedence order:
    ///
    /// 1. `CELL_EFAULT` if `pos_out_ptr` is invalid or misaligned.
    /// 2. `CELL_EINVAL` if `whence` is outside `0..=2`.
    /// 3. `CELL_EBADF` if the file descriptor is unknown.
    /// 4. `CELL_EINVAL` if the resulting offset is outside `0..=u64::MAX`.
    ///    The call writes the unchanged offset to `pos_out_ptr`. The `lv2_fs_answers` capture shows this write.
    pub(in crate::host) fn dispatch_fs_lseek(
        &mut self,
        fd: u32,
        offset: i64,
        whence: u32,
        pos_out_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        if !out_ptr_writable(rt, pos_out_ptr, 8, 8) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }

        let whence = match SeekWhence::from_guest(whence) {
            Some(w) => w,
            None => {
                return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
            }
        };

        let new_pos = match self.fs_store_mut().seek(fd, offset, whence) {
            Ok(p) => p,
            Err(FsError::UnknownFd) => {
                return Lv2Dispatch::immediate(errno::CELL_EBADF.into());
            }
            Err(FsError::SeekOutOfRange) => {
                let current = match self.fs_store_mut().seek(fd, 0, SeekWhence::Cur) {
                    Ok(pos) => pos,
                    Err(other) => {
                        self.record_invariant_break(
                            "dispatch.fs_lseek.current_offset_unreadable",
                            format_args!(
                                "FsStore::seek(fd={fd:#x}, 0, Cur) returned {other:?} \
                                 after the fd answered a seek; contract violated"
                            ),
                        );
                        return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
                    }
                };
                return Lv2Dispatch::Immediate {
                    code: errno::CELL_EINVAL.into(),
                    effects: vec![Effect::shared_write(
                        ByteRange::contiguous_u32(pos_out_ptr, 8),
                        WritePayload::from_slice(&current.to_be_bytes()),
                        requester,
                        rt.current_tick(),
                    )],
                };
            }
            Err(other) => {
                self.record_invariant_break(
                    "dispatch.fs_lseek.unexpected_fs_error",
                    format_args!(
                        "FsStore::seek returned {other:?} for fd={fd:#x} \
                         offset={offset} whence={whence:?}; contract violated"
                    ),
                );
                return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
            }
        };

        let write = Effect::shared_write(
            ByteRange::contiguous_u32(pos_out_ptr, 8),
            WritePayload::from_slice(&new_pos.to_be_bytes()),
            requester,
            rt.current_tick(),
        );
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![write],
        }
    }
}

#[cfg(test)]
#[path = "tests/lseek_tests.rs"]
mod tests;

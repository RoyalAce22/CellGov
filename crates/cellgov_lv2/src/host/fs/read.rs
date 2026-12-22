//! `sys_fs_read` host dispatch.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::Lv2Dispatch;
use crate::host::{Lv2Host, Lv2Runtime};

use super::ptr::out_ptr_writable;

impl Lv2Host {
    /// Reads from the descriptor's current offset and advances it by the number of bytes the call reads.
    ///
    /// # Errors
    ///
    /// In precedence order:
    ///
    /// 1. `CELL_EFAULT` if `nread_out_ptr` is null, misaligned, or unwritable.
    /// 2. `CELL_EBADF` if the file descriptor is unknown.
    /// 3. `CELL_EFAULT` if `nbytes > 0` and the buffer is unwritable.
    ///    The call writes a zero count and leaves the offset unchanged (`lv2_fs_answers`).
    pub(in crate::host) fn dispatch_fs_read(
        &mut self,
        fd: u32,
        buf_ptr: u32,
        nbytes: u64,
        nread_out_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        if !out_ptr_writable(rt, nread_out_ptr, 8, 8) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }

        // Check that `fd` exists before the buffer check so `CELL_EBADF` takes precedence.
        if self.fs_store().fstat(fd).is_err() {
            return Lv2Dispatch::immediate(errno::CELL_EBADF.into());
        }

        let nbytes_usize = usize::try_from(nbytes).unwrap_or(usize::MAX);

        // Check the buffer first so a refused read leaves the file offset unchanged.
        if nbytes > 0 && !rt.writable(buf_ptr as u64, nbytes_usize) {
            return Lv2Dispatch::Immediate {
                code: errno::CELL_EFAULT.into(),
                effects: vec![Effect::shared_write(
                    ByteRange::contiguous_u32(nread_out_ptr, 8),
                    WritePayload::from_slice(&0u64.to_be_bytes()),
                    requester,
                    rt.current_tick(),
                )],
            };
        }

        let bytes_read = match self.fs_store_mut().read_at(fd, nbytes_usize) {
            Ok(b) => b,
            Err(other) => {
                self.record_invariant_break(
                    "dispatch.fs_read.unexpected_fs_error",
                    format_args!(
                        "FsStore::read_at returned {other:?} for fd={fd:#x} \
                         (fstat said valid); contract violated"
                    ),
                );
                return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
            }
        };

        let nread = bytes_read.len() as u64;
        let tick = rt.current_tick();
        let mut effects = Vec::with_capacity(2);
        if !bytes_read.is_empty() {
            effects.push(Effect::shared_write(
                ByteRange::new(GuestAddr::new(buf_ptr as u64), bytes_read.len() as u64)
                    .expect("buf_ptr range pre-validated by writable() above"),
                WritePayload::from_slice(&bytes_read),
                requester,
                tick,
            ));
        }
        effects.push(Effect::shared_write(
            ByteRange::contiguous_u32(nread_out_ptr, 8),
            WritePayload::from_slice(&nread.to_be_bytes()),
            requester,
            tick,
        ));
        Lv2Dispatch::Immediate { code: 0, effects }
    }
}

#[cfg(test)]
#[path = "tests/read_tests.rs"]
mod tests;

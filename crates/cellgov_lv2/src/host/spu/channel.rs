//! Per-thread channels and configuration: the inbound mailbox, the
//! signal-notification registers, and the signal configuration.

use cellgov_effects::{Effect, MailboxMessage, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::spu;
use cellgov_sync::MailboxId;
use cellgov_time::GuestTicks;

use crate::dispatch::Lv2Dispatch;
use crate::host::Lv2Host;

impl Lv2Host {
    /// `sys_spu_thread_write_spu_mb`
    /// ([`cellgov_ps3_abi::lv2::syscall::SPU_THREAD_WRITE_MB`]):
    /// deposit `value` in the inbound mailbox of the running SPU that
    /// `thread_id` names.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` when no running SPU carries `thread_id`.
    pub(in crate::host) fn dispatch_write_mb(
        &self,
        thread_id: u32,
        value: u32,
        requester: UnitId,
    ) -> Lv2Dispatch {
        let target_uid = match self.state.groups.running_unit_for_thread(thread_id) {
            Some(uid) => uid,
            None => {
                return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
            }
        };
        let effect = Effect::MailboxSend {
            mailbox: MailboxId::new(target_uid.raw()),
            message: MailboxMessage::new(value),
            source: requester,
        };
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![effect],
        }
    }

    /// Writes signal-notification register `number + 1` for [`crate::Lv2Request::SpuThreadWriteSnr`].
    ///
    /// A running SPU applies its live signal mode. Outside a run, the thread
    /// applies its stored mode and keeps the result for its next start.
    /// The `spu_snr_outside_run` capture covers writes before the first start and between runs.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` if `number` is neither 0 nor 1. This check comes first,
    ///   as in `spu_signal_mbox_edges`.
    /// - `CELL_ESRCH` if the thread is unknown.
    pub(in crate::host) fn dispatch_write_snr(
        &mut self,
        thread_id: u32,
        number: u32,
        value: u32,
        requester: UnitId,
    ) -> Lv2Dispatch {
        let Ok(register @ 0..=1) = u8::try_from(number) else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        let Some(target) = self.state.groups.running_unit_for_thread(thread_id) else {
            if self.state.groups.save_signal(thread_id, register, value) {
                return Lv2Dispatch::immediate(0);
            }
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![Effect::SpuSignalWrite {
                target,
                register,
                value,
                source: requester,
            }],
        }
    }

    /// Sets an initialized thread's signal modes for [`crate::Lv2Request::SpuThreadSetSpuCfg`].
    ///
    /// Bit 0 selects OR mode for register 1. Bit 1 selects OR mode for register 2.
    /// A change during a run lasts for that run only, as in `spu_signal_mbox_edges`.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` if `value` sets any bit above bit 1. This check comes first,
    ///   as in `spu_signal_mbox_edges`.
    /// - `CELL_ESRCH` if the thread is unknown.
    pub(in crate::host) fn dispatch_set_spu_cfg(
        &mut self,
        thread_id: u32,
        value: u64,
    ) -> Lv2Dispatch {
        if value > spu::SPU_CFG_SIGNAL_MODE_BITS {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if !self.state.groups.set_signal_config(thread_id, value) {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        Lv2Dispatch::immediate(0)
    }

    /// Writes the signal modes as a `u64` for [`crate::Lv2Request::SpuThreadGetSpuCfg`].
    ///
    /// The call reads the live configuration during a run and the stored
    /// configuration outside a run.
    ///
    /// # Errors
    ///
    /// The `spu_signal_mbox_edges` capture shows this order:
    ///
    /// - `CELL_ESRCH` if the thread is unknown.
    /// - `CELL_EFAULT` if `value_ptr` is null.
    pub(in crate::host) fn dispatch_get_spu_cfg(
        &self,
        thread_id: u32,
        value_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(config) = self.state.groups.signal_config(thread_id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if let Some(refusal) = self.efault_if_null(&[value_ptr]) {
            return refusal;
        }
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![Effect::shared_write(
                ByteRange::contiguous_u32(value_ptr, 8),
                WritePayload::from_slice(&config.to_be_bytes()),
                requester,
                tick,
            )],
        }
    }
}

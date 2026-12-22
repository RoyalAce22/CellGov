//! Handles LV2 calls for Raw SPU lifecycle, interrupts, mailboxes, signal configuration,
//! and page-fault recovery.
//!
//! When an interrupt call takes both a class and an output pointer, it checks these arguments in this order.
//! The `spu_raw_lifecycle` capture shows the order.
//!
//! 1. `CELL_EINVAL` for a class other than 0 or 2.
//! 2. `CELL_ESRCH` for an unknown id.
//! 3. `CELL_EFAULT` if the call cannot write its output word.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno::{self, Lv2ErrCode};
use cellgov_time::GuestTicks;

use crate::dispatch::Lv2Dispatch;
use crate::host::{Lv2Host, Lv2Runtime};
use crate::raw_spu::RawSpuError;

fn errno_of(err: RawSpuError) -> Lv2ErrCode {
    match err {
        RawSpuError::Unknown => errno::CELL_ESRCH,
        RawSpuError::Exhausted | RawSpuError::TagExists { .. } => errno::CELL_EAGAIN,
        RawSpuError::InvalidClass { .. } | RawSpuError::NoPageFault => errno::CELL_EINVAL,
    }
}

fn refuse(err: RawSpuError) -> Lv2Dispatch {
    Lv2Dispatch::immediate(errno_of(err).into())
}

fn out_writable(rt: &dyn Lv2Runtime, ptr: u32, len: usize) -> bool {
    ptr != 0 && rt.writable(u64::from(ptr), len)
}

#[derive(Clone, Copy)]
struct Out<'a> {
    rt: &'a dyn Lv2Runtime,
    requester: UnitId,
    tick: GuestTicks,
}

impl Out<'_> {
    /// Stages an output write only if the whole word is writable.
    fn write(self, ptr: u32, bytes: &[u8]) -> Lv2Dispatch {
        if !out_writable(self.rt, ptr, bytes.len()) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![Effect::shared_write(
                ByteRange::contiguous_u32(ptr, bytes.len() as u32),
                WritePayload::from_slice(bytes),
                self.requester,
                self.tick,
            )],
        }
    }
}

impl Lv2Host {
    /// Enter `unit`, which the runtime registered for
    /// [`Lv2Dispatch::RawSpuCreate`], as Raw SPU `id`.
    pub fn record_raw_spu(&mut self, id: u32, unit: UnitId) {
        self.state.raw_spus.insert(id, unit);
    }

    /// The unit that runs Raw SPU `id`, or `None` when no Raw SPU has
    /// the id.
    pub fn raw_spu_unit(&self, id: u32) -> Option<UnitId> {
        self.state.raw_spus.get(id).ok().map(|spu| spu.unit())
    }

    /// Stages the lowest free Raw SPU ID for the runtime to write to `id_ptr`.
    /// The syscall returns status separately.
    ///
    /// # Errors
    ///
    /// The `spu_raw_lifecycle` capture shows this order:
    ///
    /// 1. `CELL_EAGAIN` when existing Raw SPUs reach the `sys_spu_initialize` limit.
    /// 2. `CELL_EFAULT` if the call cannot write the 32-bit id. The call creates nothing.
    pub(in crate::host) fn dispatch_raw_spu_create(
        &self,
        id_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let pid = self.state.processes.process_of_unit(requester);
        let id = match self
            .state
            .raw_spus
            .free_id(self.state.groups.raw_limit(pid))
        {
            Ok(id) => id,
            Err(err) => return refuse(err),
        };
        let out = Out {
            rt,
            requester,
            tick,
        };
        match out.write(id_ptr, &id.to_be_bytes()) {
            Lv2Dispatch::Immediate { code: 0, effects } => {
                Lv2Dispatch::RawSpuCreate { id, effects }
            }
            refusal => refusal,
        }
    }

    /// `sys_raw_spu_destroy`
    /// ([`cellgov_ps3_abi::lv2::syscall::RAW_SPU_DESTROY`]): remove the
    /// Raw SPU with its interrupt tags, and hand the runtime its unit to
    /// finish.
    pub(in crate::host) fn dispatch_raw_spu_destroy(&mut self, id: u32) -> Lv2Dispatch {
        match self.state.raw_spus.remove(id) {
            Ok(spu) => Lv2Dispatch::RawSpuDestroy {
                id,
                unit: spu.unit(),
            },
            Err(err) => refuse(err),
        }
    }

    /// Creates the interrupt tag for `class` and writes its 32-bit id.
    ///
    /// The syscall ignores the hardware-thread argument. If the tag pointer is unwritable,
    /// the call creates no tag, as in the `spu_raw_lifecycle` capture.
    pub(in crate::host) fn dispatch_raw_spu_create_interrupt_tag(
        &mut self,
        id: u32,
        class: u32,
        tag_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if let Err(err) = self.state.raw_spus.check_class(id, class) {
            return refuse(err);
        }
        if !out_writable(rt, tag_ptr, 4) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let out = Out {
            rt,
            requester,
            tick,
        };
        match self.state.raw_spus.create_interrupt_tag(id, class) {
            Ok(tag) => out.write(tag_ptr, &tag.to_be_bytes()),
            Err(err) => refuse(err),
        }
    }

    /// `sys_raw_spu_set_int_mask`
    /// ([`cellgov_ps3_abi::lv2::syscall::RAW_SPU_SET_INT_MASK`]).
    pub(in crate::host) fn dispatch_raw_spu_set_int_mask(
        &mut self,
        id: u32,
        class: u32,
        mask: u64,
    ) -> Lv2Dispatch {
        match self.state.raw_spus.set_int_mask(id, class, mask) {
            Ok(()) => Lv2Dispatch::immediate(0),
            Err(err) => refuse(err),
        }
    }

    /// `sys_raw_spu_get_int_mask`
    /// ([`cellgov_ps3_abi::lv2::syscall::RAW_SPU_GET_INT_MASK`]): write
    /// the mask as a 64-bit word.
    pub(in crate::host) fn dispatch_raw_spu_get_int_mask(
        &self,
        id: u32,
        class: u32,
        mask_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let out = Out {
            rt,
            requester,
            tick,
        };
        match self.state.raw_spus.int_mask(id, class) {
            Ok(mask) => out.write(mask_ptr, &mask.to_be_bytes()),
            Err(err) => refuse(err),
        }
    }

    /// `sys_raw_spu_set_int_stat`
    /// ([`cellgov_ps3_abi::lv2::syscall::RAW_SPU_SET_INT_STAT`]): clear
    /// the status bits `stat` sets.
    pub(in crate::host) fn dispatch_raw_spu_set_int_stat(
        &mut self,
        id: u32,
        class: u32,
        stat: u64,
    ) -> Lv2Dispatch {
        match self.state.raw_spus.clear_int_stat(id, class, stat) {
            Ok(()) => Lv2Dispatch::immediate(0),
            Err(err) => refuse(err),
        }
    }

    /// `sys_raw_spu_get_int_stat`
    /// ([`cellgov_ps3_abi::lv2::syscall::RAW_SPU_GET_INT_STAT`]): write
    /// the status as a 64-bit word.
    pub(in crate::host) fn dispatch_raw_spu_get_int_stat(
        &self,
        id: u32,
        class: u32,
        stat_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let out = Out {
            rt,
            requester,
            tick,
        };
        match self.state.raw_spus.int_stat(id, class) {
            Ok(stat) => out.write(stat_ptr, &stat.to_be_bytes()),
            Err(err) => refuse(err),
        }
    }

    /// Requests a PU interrupt mailbox read from the runtime.
    ///
    /// If the id and output pointer are valid, the call returns `CELL_OK` even for an empty mailbox.
    pub(in crate::host) fn dispatch_raw_spu_read_puint_mb(
        &self,
        id: u32,
        value_ptr: u32,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        let unit = match self.state.raw_spus.get(id) {
            Ok(spu) => spu.unit(),
            Err(err) => return refuse(err),
        };
        if !out_writable(rt, value_ptr, 4) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        Lv2Dispatch::RawSpuReadPuintMb {
            id,
            unit,
            value_ptr,
        }
    }

    /// Returns the signal-notification modes for `unit`.
    ///
    /// In the return value, low bits 0 and 1 select OR mode for signals 1 and 2, respectively.
    ///
    /// [CBEA p:239 s:16.4] SPU_Cfg bit 63 sets signal notification 1's mode and bit 62 signal notification 2's; 1 is logical OR.
    pub fn signal_config_of_spu(&self, unit: UnitId) -> Option<u64> {
        self.thread_groups()
            .signal_config_of_unit(unit)
            .or_else(|| {
                let (id, _) = self.raw_spu_units().find(|&(_, u)| u == unit)?;
                self.state.raw_spus.cfg(id).ok().map(u64::from)
            })
    }

    /// Every Raw SPU's id and unit, in id order.
    pub fn raw_spu_units(&self) -> impl Iterator<Item = (u32, UnitId)> + '_ {
        self.state.raw_spus.units()
    }

    /// Latch the interrupt status bits `stat` of `class` for the Raw SPU
    /// `id`. Returns `false` when no Raw SPU has the id or the class is
    /// not one a process may reach.
    pub fn raise_raw_spu_int_stat(&mut self, id: u32, class: u32, stat: u64) -> bool {
        self.state.raw_spus.raise_int_stat(id, class, stat).is_ok()
    }

    /// Updates and returns the Raw SPU's PU interrupt mailbox word.
    /// If `word` is `None`, returns the previous word.
    /// Returns `None` if the id is unknown.
    pub fn load_raw_spu_puint_mb(&mut self, id: u32, word: Option<u32>) -> Option<u32> {
        if let Some(word) = word {
            self.state.raw_spus.set_puint_mb(id, word).ok()?;
        }
        self.state.raw_spus.puint_mb(id).ok()
    }

    /// `sys_raw_spu_set_spu_cfg`
    /// ([`cellgov_ps3_abi::lv2::syscall::RAW_SPU_SET_SPU_CFG`]).
    pub(in crate::host) fn dispatch_raw_spu_set_spu_cfg(
        &mut self,
        id: u32,
        value: u32,
    ) -> Lv2Dispatch {
        match self.state.raw_spus.set_cfg(id, value) {
            Ok(()) => Lv2Dispatch::immediate(0),
            Err(err) => refuse(err),
        }
    }

    /// `sys_raw_spu_get_spu_cfg`
    /// ([`cellgov_ps3_abi::lv2::syscall::RAW_SPU_GET_SPU_CFG`]): write
    /// the `SPU_Cfg` word as a 32-bit word.
    pub(in crate::host) fn dispatch_raw_spu_get_spu_cfg(
        &self,
        id: u32,
        value_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let out = Out {
            rt,
            requester,
            tick,
        };
        match self.state.raw_spus.cfg(id) {
            Ok(cfg) => out.write(value_ptr, &cfg.to_be_bytes()),
            Err(err) => refuse(err),
        }
    }

    /// `sys_raw_spu_recover_page_fault`
    /// ([`cellgov_ps3_abi::lv2::syscall::RAW_SPU_RECOVER_PAGE_FAULT`]).
    pub(in crate::host) fn dispatch_raw_spu_recover_page_fault(&self, id: u32) -> Lv2Dispatch {
        match self.state.raw_spus.recover_page_fault(id) {
            Ok(()) => Lv2Dispatch::immediate(0),
            Err(err) => refuse(err),
        }
    }
}

#[cfg(test)]
#[path = "tests/raw_spu_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/raw_spu_status_console_tests.rs"]
mod status_console_tests;

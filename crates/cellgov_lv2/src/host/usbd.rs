//! Models the guest USB driver on a bus with no attached devices. Event readers park until a driver handle finalizes.
//! The `lv2_usbd_config_hid` capture covers initialize, finalize, unregister, and event detection.

use std::collections::{BTreeSet, VecDeque};

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::usbd as usb;
use cellgov_time::GuestTicks;

use crate::dispatch::{Lv2BlockReason, Lv2Dispatch, PendingResponse};
use crate::host::{Lv2Host, Lv2Runtime};
use crate::ppu_thread::PpuThreadId;

/// An event reader parked on a driver handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UsbdWaiter {
    pub thread: PpuThreadId,
    pub handle: u32,
    /// Guest addresses for the three 64-bit event values.
    pub out_ptrs: [u32; 3],
}

/// Uses fixed field numbers for the USB driver's sync-state hash.
/// The destructure requires the hash implementation to account for every state field.
impl cellgov_mem::lanes::LaneValue for UsbdState {
    fn lanes(&self, lanes: &mut cellgov_mem::lanes::ObjectLanes) {
        let Self {
            handles,
            ldds,
            waiters,
        } = self;
        lanes.lane(1, 0, handles.len() as u64);
        for (slot, handle) in handles.iter().enumerate() {
            lanes.lane(2, slot as u64, u64::from(*handle));
        }
        lanes.lane(3, 0, ldds.len() as u64);
        for (slot, product) in ldds.iter().enumerate() {
            lanes.bytes(4, &[slot as u64], product);
        }
        lanes.lane(5, 0, waiters.len() as u64);
        for (slot, w) in waiters.iter().enumerate() {
            let slot = slot as u64;
            lanes.lane(6, slot, w.thread.raw());
            lanes.lane(7, slot, u64::from(w.handle));
            for (i, ptr) in w.out_ptrs.iter().enumerate() {
                lanes.lane(8 + i as u8, slot, u64::from(*ptr));
            }
        }
    }
}

/// Stores USB driver handles, registered logical device drivers, and parked readers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UsbdState {
    handles: BTreeSet<u32>,
    /// The guest's registered product strings. Duplicate registrations share one entry.
    ldds: BTreeSet<Vec<u8>>,
    /// Readers in the order that finalize wakes them, across all handles.
    waiters: VecDeque<UsbdWaiter>,
}

impl UsbdState {
    pub(crate) fn new() -> Self {
        Self {
            handles: BTreeSet::new(),
            ldds: BTreeSet::new(),
            waiters: VecDeque::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn ldds(&self) -> &BTreeSet<Vec<u8>> {
        &self.ldds
    }

    /// Checks whether the driver state still matches its initial state.
    #[cfg(test)]
    pub(crate) fn is_pristine(&self) -> bool {
        *self == Self::new()
    }

    /// Computes the USB driver's term of the sync-state sum on read.
    pub(crate) fn sync_term(&self) -> u128 {
        cellgov_mem::lanes::value_term(cellgov_mem::lanes::source::USBD, 0, self)
    }

    #[cfg(test)]
    pub(crate) fn handles(&self) -> &BTreeSet<u32> {
        &self.handles
    }

    #[cfg(test)]
    pub(crate) fn waiters(&self) -> &VecDeque<UsbdWaiter> {
        &self.waiters
    }

    /// Removes and returns readers for threads that exit.
    /// Readers that remain keep their wake order.
    #[must_use = "the purged readers are the only witness that these wakes were cancelled"]
    pub(crate) fn purge_waiters_of(&mut self, threads: &BTreeSet<PpuThreadId>) -> Vec<UsbdWaiter> {
        let mut removed = Vec::new();
        self.waiters.retain(|w| {
            if threads.contains(&w.thread) {
                removed.push(*w);
                false
            } else {
                true
            }
        });
        removed
    }
}

impl Lv2Host {
    /// Allocates a fresh driver handle (530). Earlier handles stay live until finalize.
    ///
    /// # Errors
    ///
    /// - `CELL_EFAULT` for a null `handle_ptr`.
    /// - `CELL_EAGAIN` when the kernel-id table is full.
    pub(super) fn dispatch_usbd_initialize(
        &mut self,
        handle_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if let Some(d) = self.efault_if_null(&[handle_ptr]) {
            return d;
        }
        let Some(handle) = self.alloc_id(
            requester,
            cellgov_ps3_abi::lv2::kernel_id::USBD_HANDLE_CLASS,
        ) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        self.state.usbd.handles.insert(handle);
        self.immediate_write_u32(handle, handle_ptr, requester, tick)
    }

    /// Finalizes a driver handle and wakes readers across all handles (531).
    /// CellGov wakes them in park order and writes `(SYS_USBD_TERMINATE, 0, 0)` to each reader.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for a handle no initialize minted or one already
    ///   finalized.
    pub(super) fn dispatch_usbd_finalize(
        &mut self,
        handle: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if !self.state.usbd.handles.remove(&handle) {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        self.release_id(handle);
        let waiters: Vec<UsbdWaiter> = self.state.usbd.waiters.drain(..).collect();
        if waiters.is_empty() {
            return Lv2Dispatch::immediate(0);
        }
        let mut woken_unit_ids = Vec::with_capacity(waiters.len());
        let mut response_updates = Vec::with_capacity(waiters.len());
        let mut effects = Vec::with_capacity(waiters.len() * 3);
        for w in waiters {
            let Some(unit) = self.resolve_wake_thread(w.thread, "usbd_finalize.waiter") else {
                continue;
            };
            woken_unit_ids.push(unit);
            response_updates.push((unit, PendingResponse::ReturnCode { code: 0 }));
            for (ptr, value) in w.out_ptrs.into_iter().zip([usb::SYS_USBD_TERMINATE, 0, 0]) {
                effects.push(Effect::shared_write(
                    ByteRange::contiguous_u32(ptr, 8),
                    WritePayload::from_slice(&value.to_be_bytes()),
                    requester,
                    tick,
                ));
            }
        }
        if woken_unit_ids.is_empty() {
            return Lv2Dispatch::immediate(0);
        }
        Lv2Dispatch::WakeAndReturn {
            code: 0,
            woken_unit_ids,
            response_updates,
            effects,
        }
    }

    /// Returns zero attached devices without writing to guest memory (532).
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` for a handle no initialize minted.
    pub(super) fn dispatch_usbd_get_device_list(&mut self, handle: u32) -> Lv2Dispatch {
        if !self.state.usbd.handles.contains(&handle) {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        Lv2Dispatch::immediate(0)
    }

    fn usbd_product(
        &self,
        handle: u32,
        product_ptr: u32,
        product_len: u32,
        rt: &dyn Lv2Runtime,
    ) -> Result<Vec<u8>, errno::Lv2ErrCode> {
        if !self.state.usbd.handles.contains(&handle) {
            return Err(errno::CELL_ESRCH);
        }
        // The kernel signature carries the length as a u16.
        let len = usize::from(product_len as u16);
        if len == 0 {
            return Ok(Vec::new());
        }
        rt.read_committed(u64::from(product_ptr), len)
            .map(std::borrow::Cow::into_owned)
            .ok_or(errno::CELL_EFAULT)
    }

    /// Registers a product string (535). A duplicate registration succeeds.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` if the handle is unknown. CellGov uses the same check as unregister.
    /// - `CELL_EFAULT` for an unreadable product string.
    pub(super) fn dispatch_usbd_register_ldd(
        &mut self,
        handle: u32,
        product_ptr: u32,
        product_len: u32,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        let product = match self.usbd_product(handle, product_ptr, product_len, rt) {
            Ok(p) => p,
            Err(code) => return Lv2Dispatch::immediate(code.into()),
        };
        self.state.usbd.ldds.insert(product);
        Lv2Dispatch::immediate(0)
    }

    /// Removes a registered product string (536).
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for a handle no initialize minted.
    /// - `CELL_EFAULT` for an unreadable product string.
    /// - [`usb::SYS_USBD_ERROR_PRODUCT_NOT_REGISTERED`] for a product no
    ///   register recorded.
    pub(super) fn dispatch_usbd_unregister_ldd(
        &mut self,
        handle: u32,
        product_ptr: u32,
        product_len: u32,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        let product = match self.usbd_product(handle, product_ptr, product_len, rt) {
            Ok(p) => p,
            Err(code) => return Lv2Dispatch::immediate(code.into()),
        };
        if !self.state.usbd.ldds.remove(&product) {
            return Lv2Dispatch::immediate(usb::SYS_USBD_ERROR_PRODUCT_NOT_REGISTERED.into());
        }
        Lv2Dispatch::immediate(0)
    }

    /// Checks the descriptor pointer before counting an empty-bus refusal (534).
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` if the handle is unknown, the pointer is null, or the bus is empty.
    pub(super) fn dispatch_usbd_get_descriptor(
        &mut self,
        handle: u32,
        desc_ptr: u32,
    ) -> Lv2Dispatch {
        if !self.state.usbd.handles.contains(&handle) || desc_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        self.dispatch_usbd_no_device(handle)
    }

    /// Refuses device and pipe requests on an empty bus.
    /// Only a call with a valid driver handle counts as an empty-bus refusal.
    ///
    /// These requests share this handler:
    ///
    /// - [`crate::Lv2Request::UsbdGetDescriptorSize`]
    /// - [`crate::Lv2Request::UsbdOpenPipe`]
    /// - [`crate::Lv2Request::UsbdOpenDefaultPipe`]
    /// - [`crate::Lv2Request::UsbdClosePipe`]
    ///
    /// # Errors
    ///
    /// Returns `CELL_EINVAL`.
    pub(super) fn dispatch_usbd_no_device(&mut self, handle: u32) -> Lv2Dispatch {
        if self.state.usbd.handles.contains(&handle) {
            self.obs.usbd_no_device_refusals += 1;
        }
        Lv2Dispatch::immediate(errno::CELL_EINVAL.into())
    }

    /// Parks the event reader until a driver handle finalizes (540).
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` if the handle is unknown.
    /// - `CELL_EFAULT` if an output pointer is null or unwritable.
    /// - `CELL_ESRCH` if the caller has no PPU thread record or already has a parked reader.
    pub(super) fn dispatch_usbd_receive_event(
        &mut self,
        handle: u32,
        out_ptrs: [u32; 3],
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        if !self.state.usbd.handles.contains(&handle) {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if let Some(d) = self.efault_if_null(&out_ptrs) {
            return d;
        }
        if out_ptrs.iter().any(|&p| !rt.writable(u64::from(p), 8)) {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let Some(thread) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            self.log_invariant_break(
                "dispatch.usbd_receive_caller_without_thread_record",
                format_args!("sys_usbd_receive_event: unit {requester:?} has no PPU thread record"),
            );
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if self.state.usbd.waiters.iter().any(|w| w.thread == thread) {
            // A second record would wake the thread twice.
            self.log_invariant_break(
                "dispatch.usbd_reader_reparked",
                format_args!(
                    "sys_usbd_receive_event: {thread:?} is already parked; returning CELL_ESRCH"
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        self.state.usbd.waiters.push_back(UsbdWaiter {
            thread,
            handle,
            out_ptrs,
        });
        Lv2Dispatch::Block {
            reason: Lv2BlockReason::UsbdEvent { handle },
            pending: PendingResponse::ReturnCode { code: 0 },
            effects: vec![],
        }
    }

    /// Returns `CELL_ENOSYS` for event detection (541), as in `lv2_usbd_config_hid`.
    pub(super) fn dispatch_usbd_detect_event(&self) -> Lv2Dispatch {
        Lv2Dispatch::immediate(errno::CELL_ENOSYS.into())
    }
}

#[cfg(test)]
#[path = "tests/usbd_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/usbd_lanes_tests.rs"]
mod lanes_tests;

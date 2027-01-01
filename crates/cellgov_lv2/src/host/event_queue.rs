//! LV2 dispatch for event queues. Each queue buffers four-word events in FIFO order.
//! A send must stage the event payload before it wakes a parked receiver.

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv2::process::{SYS_EVENT_PORT_OBJECT, SYS_EVENT_QUEUE_OBJECT};
use cellgov_ps3_abi::lv2::sync::{
    SYS_EVENT_PORT_IPC, SYS_EVENT_PORT_LOCAL, SYS_EVENT_QUEUE_MAX_SIZE, SYS_PPU_QUEUE,
    SYS_SYNC_FIFO,
};
use cellgov_ps3_abi::lv2::{errno, syscall};

use crate::dispatch::{Lv2Dispatch, PendingResponse};
use crate::host::diagnostics::wake_or_ok;
use crate::host::{Lv2Host, Lv2Runtime};
use crate::sync_primitives::EventPayload;
use cellgov_time::GuestTicks;

/// The protocol and the type that every queue of CellGov has.
const MODELLED_ATTRIBUTE: [u32; 2] = [SYS_SYNC_FIFO, SYS_PPU_QUEUE];

impl Lv2Host {
    /// Registers a queue by its nonzero IPC key for `sys_event_port_connect_ipc`.
    /// A size of zero selects 127 entries. The attribute changes no result.
    ///
    /// # Errors
    ///
    /// - `CELL_ENOMEM` when the queue table rejects the ID.
    /// - `CELL_EEXIST` when another queue uses `ipc_key`.
    /// - `CELL_EAGAIN` when the kernel ID table is full.
    pub(super) fn dispatch_event_queue_create(
        &mut self,
        id_ptr: u32,
        attr_ptr: u32,
        ipc_key: u64,
        size: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        if ipc_key != 0 && self.derived.event_queue_ipc.contains_key(&ipc_key) {
            if super::is_system_ipc_key(ipc_key) {
                self.obs.system_ipc_witness.event_queue_references += 1;
                self.obs.system_ipc_witness.note_key(ipc_key);
            }
            return Lv2Dispatch::immediate(errno::CELL_EEXIST.into());
        }
        // CellGov also accepts a size above the maximum.
        let effective_size = if size == 0 {
            SYS_EVENT_QUEUE_MAX_SIZE
        } else {
            size
        };
        let Some(id) = self.alloc_id(requester, SYS_EVENT_QUEUE_OBJECT) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        if !self.state.event_queues.create_with_id(id, effective_size) {
            self.release_id(id);
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        }
        if ipc_key != 0 {
            self.derived.event_queue_ipc_keys.insert(id, ipc_key);
            self.derived.event_queue_ipc.insert(ipc_key, id);
            if super::is_system_ipc_key(ipc_key) {
                self.obs.system_ipc_witness.event_queue_creates += 1;
                self.obs.system_ipc_witness.note_key(ipc_key);
            }
        }
        let attribute = [0, 4].map(|field| rt.peek_be_u32(u64::from(attr_ptr) + field));
        if attribute != MODELLED_ATTRIBUTE.map(Some) {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "an event queue attribute other than FIFO and PPU",
            ));
        }
        if !(1..=SYS_EVENT_QUEUE_MAX_SIZE).contains(&size) {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "an event queue size outside 1 to 127",
            ));
        }
        self.immediate_write_u32(id, id_ptr, requester, rt.current_tick())
    }

    /// Creates an event port with no queue binding.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` for a type outside `SYS_EVENT_PORT_LOCAL` and `SYS_EVENT_PORT_IPC`.
    /// - `CELL_EAGAIN` when the kernel ID table is full.
    ///
    /// Facts: `lv2.event_queue.port_create_types`.
    pub(super) fn dispatch_event_port_create(
        &mut self,
        id_ptr: u32,
        port_type: u64,
        name: u64,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if port_type != SYS_EVENT_PORT_LOCAL && port_type != SYS_EVENT_PORT_IPC {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let Some(id) = self.alloc_id(requester, SYS_EVENT_PORT_OBJECT) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        self.state.process_counts.event_port_inc();
        self.state.event_ports.create_with_id(id, port_type, name);
        self.immediate_write_u32(id, id_ptr, requester, tick)
    }

    /// `sys_event_port_destroy` (135).
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for an unknown port.
    /// - `CELL_EISCONN` while the port is still connected.
    pub(super) fn dispatch_event_port_destroy(&mut self, id: u32) -> Lv2Dispatch {
        use crate::sync_primitives::EventPortDestroyError as E;
        match self.state.event_ports.destroy(id) {
            Ok(()) => {
                self.state.process_counts.event_port_dec();
                self.release_id(id);
                Lv2Dispatch::immediate(0)
            }
            Err(E::UnknownPort) => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Err(E::Connected) => Lv2Dispatch::immediate(errno::CELL_EISCONN.into()),
        }
    }

    /// Binds an event port to a single queue.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` when the port type does not match the connect call.
    /// - `CELL_ESRCH` when the port or the queue is absent.
    /// - `CELL_EISCONN` when the port already has a binding.
    ///
    /// Facts: `lv2.event_queue.ipc_connect_type`, `lv2.event_queue.ipc_connect_unknown`, `lv2.event_queue.ipc_connect_already_bound`.
    fn dispatch_event_port_connect(
        &mut self,
        port_id: u32,
        queue_id: Option<u32>,
        required_type: u64,
    ) -> Lv2Dispatch {
        use crate::sync_primitives::EventPortConnectError as E;
        let Some(queue_id) = queue_id else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if self.state.event_queues.lookup(queue_id).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        match self
            .state
            .event_ports
            .connect(port_id, queue_id, required_type)
        {
            Ok(()) => Lv2Dispatch::immediate(0),
            Err(E::UnknownPort) => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Err(E::WrongType) => Lv2Dispatch::immediate(errno::CELL_EINVAL.into()),
            Err(E::AlreadyConnected) => Lv2Dispatch::immediate(errno::CELL_EISCONN.into()),
        }
    }

    pub(super) fn dispatch_event_port_connect_local(&mut self, args: [u64; 8]) -> Lv2Dispatch {
        let Some([port_id, queue_id]) = self.narrow_u32_args(
            syscall::EVENT_PORT_CONNECT_LOCAL,
            [("event_port_id", args[0]), ("event_queue_id", args[1])],
        ) else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        self.dispatch_event_port_connect(port_id, Some(queue_id), SYS_EVENT_PORT_LOCAL)
    }

    /// Connects a port to a queue by the nonzero IPC key in `args[1]`.
    /// A zero key returns `CELL_EINVAL`.
    pub(super) fn dispatch_event_port_connect_ipc(&mut self, args: [u64; 8]) -> Lv2Dispatch {
        let Some([port_id]) = self.narrow_u32_args(
            syscall::EVENT_PORT_CONNECT_IPC,
            [("event_port_id", args[0])],
        ) else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        let ipc_key = args[1];
        if ipc_key == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let queue_id = self.derived.event_queue_ipc.get(&ipc_key).copied();
        self.obs.event_port_ipc_connects.0 += 1;
        if queue_id.is_some() {
            self.obs.event_port_ipc_connects.1 += 1;
        }
        if super::is_system_ipc_key(ipc_key) {
            self.obs.system_ipc_witness.event_port_connects += 1;
            self.obs.system_ipc_witness.note_key(ipc_key);
        }
        self.dispatch_event_port_connect(port_id, queue_id, SYS_EVENT_PORT_IPC)
    }

    /// `sys_event_port_disconnect` (137).
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for an unknown port.
    /// - `CELL_ENOTCONN` when the port has no binding.
    pub(super) fn dispatch_event_port_disconnect(&mut self, args: [u64; 8]) -> Lv2Dispatch {
        use crate::sync_primitives::EventPortDisconnectError as E;
        let Some([port_id]) =
            self.narrow_u32_args(syscall::EVENT_PORT_DISCONNECT, [("event_port_id", args[0])])
        else {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        };
        match self.state.event_ports.disconnect(port_id) {
            Ok(()) => Lv2Dispatch::immediate(0),
            Err(E::UnknownPort) => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Err(E::NotConnected) => Lv2Dispatch::immediate(errno::CELL_ENOTCONN.into()),
        }
    }

    /// Destroys a queue.
    ///
    /// In [`SYS_EVENT_QUEUE_DESTROY_FORCE`] mode, each parked receiver wakes with `CELL_ECANCELED`.
    ///
    /// # Errors
    ///
    /// The host checks `mode` before the queue ID.
    ///
    /// - `CELL_EINVAL` for a mode other than 0 or [`SYS_EVENT_QUEUE_DESTROY_FORCE`].
    /// - `CELL_ESRCH` for an unknown queue.
    /// - `CELL_EBUSY` for mode 0 while a receiver waits on the queue.
    ///
    /// Facts: `lv2.event_queue.destroy_mode_order`, `lv2.event_queue.destroy_busy`, `lv2.event_queue.destroy_force`.
    ///
    /// [`SYS_EVENT_QUEUE_DESTROY_FORCE`]: cellgov_ps3_abi::lv2::sync::SYS_EVENT_QUEUE_DESTROY_FORCE
    pub(super) fn dispatch_event_queue_destroy(&mut self, id: u32, mode: u32) -> Lv2Dispatch {
        use cellgov_ps3_abi::lv2::sync::SYS_EVENT_QUEUE_DESTROY_FORCE;
        if mode != 0 && mode != SYS_EVENT_QUEUE_DESTROY_FORCE {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let Some(entry) = self.state.event_queues.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if !entry.waiters().is_empty() && mode != SYS_EVENT_QUEUE_DESTROY_FORCE {
            return Lv2Dispatch::immediate(errno::CELL_EBUSY.into());
        }
        let waiters = self
            .state
            .event_queues
            .destroy_with_waiters(id)
            .unwrap_or_default();
        self.release_id(id);
        self.state.event_ports.unbind_queue(id);
        self.state.groups.unbind_event_queue(id);
        if let Some(ipc_key) = self.derived.event_queue_ipc_keys.remove(&id) {
            if self.derived.event_queue_ipc.get(&ipc_key) == Some(&id) {
                self.derived.event_queue_ipc.remove(&ipc_key);
            }
        }
        let canceled = u64::from(errno::CELL_ECANCELED);
        let waiters = waiters.into_iter().map(|waiter| {
            let pending = PendingResponse::ReturnCode { code: canceled };
            (waiter.thread, Some(pending))
        });
        let woken = self.collect_wakes("event_queue_destroy.force", waiters);
        wake_or_ok(woken, vec![])
    }

    /// Checks that a queue does not hold buffered events and parked receivers at the same time.
    ///
    /// Call before draining the queue. A drain can hide an invariant break.
    fn note_event_queue_mutual_exclusion(&mut self, id: u32) {
        if let Some((payloads, waiters)) = self.state.event_queues.mutual_exclusion_break(id) {
            self.log_invariant_break(
                "sync_primitives.event_queue.mutual_exclusion",
                format_args!(
                    "event queue {id:#x} has {payloads} buffered payload(s) and {waiters} \
                     parked waiter(s); the waiters may be stranded on a drained queue"
                ),
            );
        }
    }

    /// Delivers the event in `r4` through `r7`, immediately or at wake.
    ///
    /// The host does not write to `out_ptr`.
    pub(super) fn dispatch_event_queue_receive(
        &mut self,
        id: u32,
        out_ptr: u32,
        requester: UnitId,
        _tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(caller) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            self.log_invariant_break(
                "dispatch.event_queue_receive_caller_without_thread_record",
                format_args!("equeue 0x{id:08x}: unit {requester:?} has no PPU thread record"),
            );
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        self.note_event_queue_mutual_exclusion(id);
        match self.state.event_queues.try_receive(id) {
            None => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Some(crate::sync_primitives::EventQueueReceive::Delivered(payload)) => {
                Lv2Dispatch::ImmediateRegisters {
                    code: 0,
                    effects: vec![],
                    registers: crate::dispatch::event_registers(&payload),
                }
            }
            Some(crate::sync_primitives::EventQueueReceive::Empty) => {
                match self.state.event_queues.enqueue_waiter(id, caller, out_ptr) {
                    Ok(()) => {}
                    Err(crate::sync_primitives::EventQueueEnqueueError::UnknownId) => {
                        return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
                    }
                    Err(crate::sync_primitives::EventQueueEnqueueError::DuplicateWaiter) => {
                        return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
                    }
                }
                Lv2Dispatch::Block {
                    reason: crate::dispatch::Lv2BlockReason::EventQueue { id },
                    pending: PendingResponse::EventQueueReceive {
                        out_ptr,
                        payload: None,
                    },
                    effects: vec![],
                }
            }
        }
    }

    pub(super) fn dispatch_event_queue_tryreceive(
        &mut self,
        id: u32,
        event_array: u32,
        size: u32,
        count_out: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        // Validate output ranges before draining the queue so invalid ranges leave its events intact.
        if ByteRange::new(GuestAddr::new(count_out as u64), 4).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        for i in 0..size as u64 {
            let addr = event_array as u64 + i * 32;
            if ByteRange::new(GuestAddr::new(addr), 32).is_none() {
                return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
            }
        }
        self.note_event_queue_mutual_exclusion(id);
        let Some(batch) = self.state.event_queues.try_receive_batch(id, size as usize) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        let count = batch.len() as u32;
        let mut effects: Vec<Effect> = Vec::with_capacity(batch.len() + 1);
        for (i, payload) in batch.iter().enumerate() {
            let mut buf = [0u8; 32];
            buf[0..8].copy_from_slice(&payload.source.to_be_bytes());
            buf[8..16].copy_from_slice(&payload.data1.to_be_bytes());
            buf[16..24].copy_from_slice(&payload.data2.to_be_bytes());
            buf[24..32].copy_from_slice(&payload.data3.to_be_bytes());
            let addr = event_array as u64 + (i as u64) * 32;
            let range = ByteRange::new(GuestAddr::new(addr), 32).expect("validated above");
            effects.push(Effect::shared_write(
                range,
                WritePayload::from_slice(&buf),
                requester,
                tick,
            ));
        }
        let count_range = ByteRange::contiguous_u32(count_out, 4);
        effects.push(Effect::shared_write(
            count_range,
            WritePayload::from_slice(&count.to_be_bytes()),
            requester,
            tick,
        ));
        Lv2Dispatch::Immediate {
            code: 0u64,
            effects,
        }
    }

    /// `sys_event_port_send` (138).
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for an unknown port, or a bound queue the table
    ///   no longer holds.
    /// - `CELL_ENOTCONN` for a port with no binding.
    /// - `CELL_EBUSY` when the queue is full.
    pub(super) fn dispatch_event_port_send(
        &mut self,
        port_id: u32,
        data1: u64,
        data2: u64,
        data3: u64,
    ) -> Lv2Dispatch {
        let Some(port) = self.state.event_ports.lookup(port_id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        let Some(queue_id) = port.queue() else {
            return Lv2Dispatch::immediate(errno::CELL_ENOTCONN.into());
        };
        let payload = EventPayload {
            source: port_id as u64,
            data1,
            data2,
            data3,
        };
        let sent = self
            .state
            .event_queues
            .send_and_wake_or_enqueue(queue_id, payload);
        if matches!(
            sent,
            crate::sync_primitives::EventQueueSend::Enqueued
                | crate::sync_primitives::EventQueueSend::Woke { .. }
        ) {
            // CellGov uses the port id as the source, and never the name of the port. No capture
            // shows the source.
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the source of an event from a port",
            ));
            if let Some(&ipc_key) = self.derived.event_queue_ipc_keys.get(&queue_id) {
                if super::is_system_ipc_key(ipc_key) {
                    self.obs.system_ipc_witness.event_queue_enqueues += 1;
                    self.obs.system_ipc_witness.note_key(ipc_key);
                }
            }
        }
        match sent {
            crate::sync_primitives::EventQueueSend::Unknown => {
                Lv2Dispatch::immediate(errno::CELL_ESRCH.into())
            }
            crate::sync_primitives::EventQueueSend::Full => {
                Lv2Dispatch::immediate(errno::CELL_EBUSY.into())
            }
            crate::sync_primitives::EventQueueSend::Enqueued => Lv2Dispatch::immediate(0),
            crate::sync_primitives::EventQueueSend::Woke {
                new_owner,
                out_ptr,
                payload,
            } => match self.resolve_wake_thread(new_owner, "event_port_send.Woke") {
                Some(unit) => Lv2Dispatch::WakeAndReturn {
                    code: 0,
                    woken_unit_ids: vec![unit],
                    response_updates: vec![(
                        unit,
                        PendingResponse::EventQueueReceive {
                            out_ptr,
                            payload: Some(payload),
                        },
                    )],
                    effects: vec![],
                },
                None => Lv2Dispatch::immediate(0),
            },
        }
    }
}

#[cfg(test)]
#[path = "tests/event_queue_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/event_queue_exclusion_tests.rs"]
mod exclusion_tests;

#[cfg(test)]
#[path = "tests/destroy_parked_console_tests.rs"]
mod destroy_parked_console_tests;

#[cfg(test)]
#[path = "tests/event_port_console_tests.rs"]
mod event_port_console_tests;

#[cfg(test)]
#[path = "tests/event_queue_destroy_mode_tests.rs"]
mod destroy_mode_tests;

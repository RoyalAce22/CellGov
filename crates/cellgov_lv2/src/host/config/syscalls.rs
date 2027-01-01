//! The `sys_config_*` syscalls, and the deliver, notify and complete steps they share.

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::config::{
    SYS_CONFIG_PADMANAGER_DS3_DESCRIPTOR, SYS_CONFIG_PADMANAGER_LISTENER_DATA_LEN,
    SYS_CONFIG_SERVICE_PADMANAGER, SYS_CONFIG_SERVICE_PADMANAGER2,
};
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::kernel_id::{
    self, CONFIG_HANDLE_CLASS, CONFIG_LISTENER_CLASS, CONFIG_SERVICE_CLASS,
};
use cellgov_time::GuestTicks;

use crate::dispatch::{Lv2Dispatch, PendingResponse};
use crate::host::{Lv2Host, Lv2Runtime};
use crate::sync_primitives::{EventPayload, EventQueueSend};

use super::table::{ConfigListener, ListenerSpec, ServiceSpec, SYS_CONFIG_DATA_CAP};

/// The part that a call lacks when it sends an event to a listener of the process that
/// registered the service. The console sends none.
///
/// Facts: `lv2.config.own_listener_notifications`.
const OWN_LISTENER: Gap = Gap::not_modelled(
    System::Lv2,
    "a config listener for a service of its own process",
);

/// A parked receiver handed a service event during one dispatch.
struct ConfigWake {
    unit: UnitId,
    out_ptr: u32,
    payload: EventPayload,
}

impl Lv2Host {
    /// `sys_config_open` (516).
    ///
    /// The first open registers the two pad-manager services with the
    /// synthetic DUALSHOCK 3 descriptor.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for an unknown event queue.
    /// - `CELL_EFAULT` for a null out-pointer.
    /// - `CELL_EAGAIN` when the kernel-id table is full.
    pub(in crate::host) fn dispatch_config_open(
        &mut self,
        equeue_id: u32,
        out_handle_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if self.state.event_queues.lookup(equeue_id).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        if out_handle_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let Some(id) = self.alloc_id(requester, CONFIG_HANDLE_CLASS) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        if !self.state.config.seeded {
            // Keep the seeded services outside the kernel ID table.
            // `lv2_config_listener_shapes` records consecutive slots for the handle and listener.
            // The seeded IDs use a nonzero low byte to distinguish them from table IDs.
            for (seed, service_id) in [
                SYS_CONFIG_SERVICE_PADMANAGER,
                SYS_CONFIG_SERVICE_PADMANAGER2,
            ]
            .into_iter()
            .enumerate()
            {
                let id = (CONFIG_SERVICE_CLASS << kernel_id::CLASS_SHIFT) | (seed as u32 + 1);
                self.state.config.insert_service(
                    id,
                    ServiceSpec {
                        service_id,
                        user_id: 0,
                        verbosity: 1,
                        data_ptr: 0,
                        size: SYS_CONFIG_PADMANAGER_DS3_DESCRIPTOR.len() as u64,
                    },
                    SYS_CONFIG_PADMANAGER_DS3_DESCRIPTOR.to_vec(),
                );
            }
            self.state.config.seeded = true;
        }
        self.state.config.insert_handle(id, equeue_id);
        self.immediate_write_u32(id, out_handle_ptr, requester, tick)
    }

    /// Closes a `sys_config` handle (517).
    /// Listeners keep their queue. The closed handle can no longer read records.
    ///
    /// # Errors
    ///
    /// `CELL_ESRCH` for an unknown handle.
    pub(in crate::host) fn dispatch_config_close(&mut self, handle: u32) -> Lv2Dispatch {
        if self.state.config.remove_handle(handle) {
            self.release_id(handle);
            Lv2Dispatch::immediate(0)
        } else {
            Lv2Dispatch::immediate(errno::CELL_ESRCH.into())
        }
    }

    /// Reads the record for a queued service event (518).
    /// The record's `registered` field and length reflect the service's state at read time.
    ///
    /// If the handle owns the event and the service still exists, the read consumes the event.
    /// This applies even if the call refuses the size or destination.
    /// The `lv2_config_event_read` and `lv2_config_event_consume` captures cover these cases.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` if the handle is unknown.
    /// - `CELL_ESRCH` if the event is unknown, consumed, or belongs to another handle.
    /// - `CELL_EINVAL` if `size` is smaller than the length that the event's `data3` announced.
    ///   This holds even for an unregistered service, whose record is shorter.
    /// - `CELL_EFAULT` if the destination is null.
    pub(in crate::host) fn dispatch_config_get_service_event(
        &mut self,
        handle: u32,
        event_id: u32,
        dst_ptr: u32,
        size: u64,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if self.state.config.handle(handle).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        let Some(event) = self.state.config.event(event_id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if event.handle != handle {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        let Some(service) = self.state.config.service(event.service) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if size < service.announced_len() as u64 {
            self.state.config.consume_event(event_id);
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let Some(record) = self.state.config.record(event_id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        self.state.config.consume_event(event_id);
        if dst_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![Effect::shared_write(
                ByteRange::contiguous_u32(dst_ptr, record.len() as u32),
                WritePayload::from_slice(&record),
                requester,
                tick,
            )],
        }
    }

    /// Registers a service listener and replays matching services in registration order (519).
    ///
    /// User-service listeners can also supply a buffer.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` if the handle is unknown.
    /// - `CELL_EFAULT` if the output pointer is null.
    /// - `CELL_EFAULT` if the data buffer is unreadable.
    /// - `CELL_EINVAL` if the buffer exceeds [`SYS_CONFIG_DATA_CAP`].
    /// - `CELL_ENOMEM` if a nonempty pad-manager buffer differs in length from [`SYS_CONFIG_PADMANAGER_LISTENER_DATA_LEN`].
    /// - `CELL_EAGAIN` if the kernel ID table is full.
    ///
    /// Facts: `lv2.config.listener_buffer_size`, `topic:lv2.config.libio_listeners`.
    pub(in crate::host) fn dispatch_config_add_service_listener(
        &mut self,
        handle: u32,
        spec: ListenerSpec,
        out_listener_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(h) = self.state.config.handle(handle) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if out_listener_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let data = match self.config_read_data("add_service_listener", spec.in_ptr, spec.size, rt) {
            Ok(data) => data,
            Err(code) => return Lv2Dispatch::immediate(code.into()),
        };
        if !data.is_empty()
            && data.len() != SYS_CONFIG_PADMANAGER_LISTENER_DATA_LEN
            && matches!(
                spec.service_id,
                SYS_CONFIG_SERVICE_PADMANAGER | SYS_CONFIG_SERVICE_PADMANAGER2
            )
        {
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        }
        let Some(id) = self.alloc_id(requester, CONFIG_LISTENER_CLASS) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        let prefix = data.first().copied();
        self.state.config.insert_listener(
            id,
            ConfigListener {
                handle,
                queue_id: h.queue_id,
                service_id: spec.service_id,
                min_verbosity: spec.min_verbosity,
                listener_type: spec.listener_type,
                data,
                delivered: 0,
            },
        );
        if spec.service_id == SYS_CONFIG_SERVICE_PADMANAGER2 && prefix.is_some_and(|b| b != 1) {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a listener buffer of the second pad manager",
            ));
        }
        let pid = self.state.processes.process_of_unit(requester);
        let mut wakes = Vec::new();
        for service in self.state.config.matching_services(id) {
            if self.state.kernel_ids.is_held_by(service, pid) {
                self.assume(OWN_LISTENER);
            }
            wakes.extend(self.config_deliver(id, service));
        }
        self.config_complete(id, out_listener_ptr, wakes, requester, tick)
    }

    /// Removes a listener and drops its unread records (520). The call ignores the handle.
    ///
    /// # Errors
    ///
    /// `CELL_ESRCH` for an unknown listener.
    pub(in crate::host) fn dispatch_config_remove_service_listener(
        &mut self,
        _handle: u32,
        listener: u32,
    ) -> Lv2Dispatch {
        if self.state.config.remove_listener(listener) {
            self.release_id(listener);
            Lv2Dispatch::immediate(0)
        } else {
            Lv2Dispatch::immediate(errno::CELL_ESRCH.into())
        }
    }

    /// Registers a service and notifies matching listeners (521). CellGov includes listeners in the caller's process.
    /// The console sends no event to a game's listener for its own service.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for an unknown handle.
    /// - `CELL_EFAULT` for a null out-pointer or an unreadable data
    ///   buffer.
    /// - `CELL_EINVAL` when the buffer exceeds [`SYS_CONFIG_DATA_CAP`].
    /// - `CELL_EAGAIN` when the kernel-id table is full.
    ///
    /// Facts: `lv2.config.own_listener_notifications`.
    pub(in crate::host) fn dispatch_config_register_service(
        &mut self,
        handle: u32,
        spec: ServiceSpec,
        out_service_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if self.state.config.handle(handle).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        if out_service_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let data = match self.config_read_data("register_service", spec.data_ptr, spec.size, rt) {
            Ok(data) => data,
            Err(code) => return Lv2Dispatch::immediate(code.into()),
        };
        let Some(id) = self.alloc_id(requester, CONFIG_SERVICE_CLASS) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        self.state.config.insert_service(id, spec, data);
        let wakes = self.config_notify_listeners(id, requester);
        self.config_complete(id, out_service_ptr, wakes, requester, tick)
    }

    /// Unregisters a service and notifies matching listeners with `registered = 0` (522).
    /// The call ignores the handle.
    ///
    /// # Errors
    ///
    /// `CELL_ESRCH` for an unknown or already-unregistered service.
    pub(in crate::host) fn dispatch_config_unregister_service(
        &mut self,
        _handle: u32,
        service: u32,
        requester: UnitId,
    ) -> Lv2Dispatch {
        if !self.state.config.unregister(service) {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        // A seeded pad-manager service holds no table entry.
        if self.state.kernel_ids.is_live(service) {
            self.release_id(service);
        }
        let notifies = !self.state.config.matching_listeners(service).is_empty();
        let wakes = self.config_notify_listeners(service, requester);
        if notifies {
            // No capture shows the length that this event reports.
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the event for a config service that ends",
            ));
        }
        self.state.config.collect_service(service);
        self.config_finish(0, wakes, vec![])
    }

    fn config_read_data(
        &mut self,
        arm: &str,
        ptr: u32,
        size: u64,
        rt: &dyn Lv2Runtime,
    ) -> Result<Vec<u8>, errno::Lv2ErrCode> {
        if size == 0 {
            return Ok(Vec::new());
        }
        if size > SYS_CONFIG_DATA_CAP {
            self.log_invariant_break(
                "dispatch.config_data_over_cap",
                format_args!(
                    "sys_config_{arm}: data buffer of {size} bytes exceeds the {SYS_CONFIG_DATA_CAP}-byte cap; returning CELL_EINVAL"
                ),
            );
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a config buffer larger than CellGov's limit",
            ));
            return Err(errno::CELL_EINVAL);
        }
        match rt.read_committed(u64::from(ptr), size as usize) {
            Some(bytes) => Ok(bytes.to_vec()),
            None => Err(errno::CELL_EFAULT),
        }
    }

    /// Returns a wake for a parked receiver that gets the service event.
    fn config_deliver(&mut self, listener: u32, service: u32) -> Option<ConfigWake> {
        let (event, queue_id, payload) = self.state.config.stage_event(listener, service)?;
        match self
            .state
            .event_queues
            .send_and_wake_or_enqueue(queue_id, payload)
        {
            EventQueueSend::Enqueued => None,
            EventQueueSend::Woke {
                new_owner,
                out_ptr,
                payload,
            } => self
                .resolve_wake_thread(new_owner, "config_deliver.Woke")
                .map(|unit| ConfigWake {
                    unit,
                    out_ptr,
                    payload,
                }),
            // Discard the record if no receiver can learn its event ID.
            EventQueueSend::Unknown | EventQueueSend::Full => {
                self.obs.config_events_dropped += 1;
                self.state.config.discard_event(event);
                None
            }
        }
    }

    /// The call is a stub when a listener is in the process of `requester`,
    /// because the console sends that listener no event.
    fn config_notify_listeners(&mut self, service: u32, requester: UnitId) -> Vec<ConfigWake> {
        let pid = self.state.processes.process_of_unit(requester);
        let mut wakes = Vec::new();
        for listener in self.state.config.matching_listeners(service) {
            if self.state.kernel_ids.is_held_by(listener, pid) {
                self.assume(OWN_LISTENER);
            }
            wakes.extend(self.config_deliver(listener, service));
        }
        wakes
    }

    fn config_complete(
        &mut self,
        id: u32,
        out_ptr: u32,
        wakes: Vec<ConfigWake>,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let write = Effect::shared_write(
            ByteRange::contiguous_u32(out_ptr, 4),
            WritePayload::from_slice(&id.to_be_bytes()),
            requester,
            tick,
        );
        self.config_finish(0, wakes, vec![write])
    }

    fn config_finish(
        &self,
        code: u64,
        wakes: Vec<ConfigWake>,
        effects: Vec<Effect>,
    ) -> Lv2Dispatch {
        if wakes.is_empty() {
            return Lv2Dispatch::Immediate { code, effects };
        }
        let woken_unit_ids = wakes.iter().map(|w| w.unit).collect();
        let response_updates = wakes
            .into_iter()
            .map(|w| {
                (
                    w.unit,
                    PendingResponse::EventQueueReceive {
                        out_ptr: w.out_ptr,
                        payload: Some(w.payload),
                    },
                )
            })
            .collect();
        Lv2Dispatch::WakeAndReturn {
            code,
            woken_unit_ids,
            response_updates,
            effects,
        }
    }
}

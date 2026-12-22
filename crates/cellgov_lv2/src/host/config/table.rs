//! The config subscription store: handles, listeners, services and the events they queue.

use cellgov_mem::lanes::{self, source, LaneMap, LaneValue, ObjectLanes};

use cellgov_ps3_abi::lv2::config::{
    SYS_CONFIG_EVENT_SOURCE_SERVICE, SYS_CONFIG_SERVICE_EVENT_HEAD_LEN,
    SYS_CONFIG_SERVICE_EVENT_UNREGISTERED_LEN, SYS_CONFIG_SERVICE_LISTENER_ONCE,
    SYS_CONFIG_SERVICE_LISTENER_REPEATING, SYS_CONFIG_SERVICE_PADMANAGER,
};

use crate::sync_primitives::EventPayload;

/// Maximum size in bytes of a listener or service buffer.
pub(crate) const SYS_CONFIG_DATA_CAP: u64 = 0x1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConfigHandle {
    pub queue_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigService {
    pub service_id: u64,
    pub user_id: u64,
    pub verbosity: u64,
    pub data: Vec<u8>,
    pub registered: bool,
    /// Registration order; replays to a new listener follow it.
    pub order: u64,
}

impl ConfigService {
    /// Length that the queued event reports in `data3`, even after unregistration.
    /// A read of an unregistered service returns the shorter [`SYS_CONFIG_SERVICE_EVENT_UNREGISTERED_LEN`] record.
    pub(super) fn announced_len(&self) -> usize {
        SYS_CONFIG_SERVICE_EVENT_HEAD_LEN + self.data.len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigListener {
    pub handle: u32,
    /// Queue that the handle names at registration. The listener keeps it after the handle closes.
    pub queue_id: u32,
    pub service_id: u64,
    pub min_verbosity: u64,
    pub listener_type: u32,
    pub data: Vec<u8>,
    /// Number of events sent to this listener, including records the guest already read.
    pub delivered: u32,
}

impl ConfigListener {
    /// Tests whether this listener can receive an event for the service.
    ///
    /// A once listener stops after its first delivery. A nonempty buffer for
    /// [`SYS_CONFIG_SERVICE_PADMANAGER`] must start with `0x01`.
    ///
    /// Facts: `lv2.config.pad_listener_buffer_prefix`.
    pub(super) fn matches(&self, service: &ConfigService) -> bool {
        match self.listener_type {
            SYS_CONFIG_SERVICE_LISTENER_ONCE if self.delivered > 0 => return false,
            SYS_CONFIG_SERVICE_LISTENER_ONCE | SYS_CONFIG_SERVICE_LISTENER_REPEATING => {}
            _ => return false,
        }
        if self.service_id != service.service_id || self.min_verbosity > service.verbosity {
            return false;
        }
        if self.service_id == SYS_CONFIG_SERVICE_PADMANAGER
            && self.data.first().is_some_and(|&lead| lead != 0x01)
        {
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConfigEvent {
    pub handle: u32,
    pub listener: u32,
    pub service: u32,
    /// Registration state announced in the event's `data2`. The record reports the service's state at read time.
    pub registered: bool,
}

impl LaneValue for ConfigHandle {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.queue_id));
    }
}

impl LaneValue for ConfigService {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.service_id);
        lanes.lane(2, 0, self.user_id);
        lanes.lane(3, 0, self.verbosity);
        lanes.lane(4, 0, u64::from(self.registered));
        lanes.lane(5, 0, self.order);
        lanes.bytes(6, &[], &self.data);
    }
}

impl LaneValue for ConfigListener {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.handle));
        lanes.lane(2, 0, u64::from(self.queue_id));
        lanes.lane(3, 0, self.service_id);
        lanes.lane(4, 0, self.min_verbosity);
        lanes.lane(5, 0, u64::from(self.listener_type));
        lanes.lane(6, 0, u64::from(self.delivered));
        lanes.bytes(7, &[], &self.data);
    }
}

impl LaneValue for ConfigEvent {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.handle));
        lanes.lane(2, 0, u64::from(self.listener));
        lanes.lane(3, 0, u64::from(self.service));
        lanes.lane(4, 0, u64::from(self.registered));
    }
}

/// Listener parameters decoded from `sys_config_add_service_listener`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::host) struct ListenerSpec {
    pub service_id: u64,
    pub min_verbosity: u64,
    pub in_ptr: u32,
    pub size: u64,
    pub listener_type: u32,
}

/// Service parameters decoded from `sys_config_register_service`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::host) struct ServiceSpec {
    pub service_id: u64,
    pub user_id: u64,
    pub verbosity: u64,
    pub data_ptr: u32,
    pub size: u64,
}

/// Stores handles, services, listeners, and queued service records.
///
/// The table retains a service while it is registered or an event refers to it.
/// It retains an event until a read consumes it or the listener is removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigTable {
    pub(super) handles: LaneMap<u32, ConfigHandle>,
    pub(super) services: LaneMap<u32, ConfigService>,
    pub(super) listeners: LaneMap<u32, ConfigListener>,
    pub(super) events: LaneMap<u32, ConfigEvent>,
    next_event_id: u32,
    next_order: u64,
    /// Tracks whether the first open registered the pad-manager services.
    pub(super) seeded: bool,
}

impl Default for ConfigTable {
    fn default() -> Self {
        Self {
            handles: LaneMap::new(source::CONFIG_HANDLE, u64::from),
            services: LaneMap::new(source::CONFIG_SERVICE, u64::from),
            listeners: LaneMap::new(source::CONFIG_LISTENER, u64::from),
            events: LaneMap::new(source::CONFIG_EVENT, u64::from),
            next_event_id: 0,
            next_order: 0,
            seeded: false,
        }
    }
}

impl ConfigTable {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Checks whether this table still has its initial state.
    #[cfg(test)]
    pub(crate) fn is_pristine(&self) -> bool {
        *self == Self::default()
    }

    #[cfg(test)]
    pub(crate) fn seeded(&self) -> bool {
        self.seeded
    }

    pub(crate) fn handle(&self, id: u32) -> Option<ConfigHandle> {
        self.handles.get(id).copied()
    }

    pub(crate) fn service(&self, id: u32) -> Option<&ConfigService> {
        self.services.get(id)
    }

    pub(crate) fn event(&self, id: u32) -> Option<ConfigEvent> {
        self.events.get(id).copied()
    }

    #[cfg(test)]
    pub(crate) fn service_count(&self) -> usize {
        self.services.len()
    }

    #[cfg(test)]
    pub(crate) fn event_count(&self) -> usize {
        self.events.len()
    }

    pub(super) fn insert_handle(&mut self, id: u32, queue_id: u32) {
        let prior = self.handles.insert(id, ConfigHandle { queue_id });
        debug_assert!(prior.is_none(), "config handle {id:#x} minted twice");
    }

    pub(super) fn insert_service(&mut self, id: u32, spec: ServiceSpec, data: Vec<u8>) {
        let order = self.next_order;
        self.next_order += 1;
        let prior = self.services.insert(
            id,
            ConfigService {
                service_id: spec.service_id,
                user_id: spec.user_id,
                verbosity: spec.verbosity,
                data,
                registered: true,
                order,
            },
        );
        debug_assert!(prior.is_none(), "config service {id:#x} minted twice");
    }

    pub(super) fn insert_listener(&mut self, id: u32, listener: ConfigListener) {
        let prior = self.listeners.insert(id, listener);
        debug_assert!(prior.is_none(), "config listener {id:#x} minted twice");
    }

    /// Returns matching registered services in registration order.
    /// An unread event can keep an unregistered service in the table.
    pub(super) fn matching_services(&self, listener: u32) -> Vec<u32> {
        let Some(l) = self.listeners.get(listener) else {
            return vec![];
        };
        let mut hits: Vec<(u64, u32)> = self
            .services
            .iter()
            .filter(|(_, s)| s.registered && l.matches(s))
            .map(|(id, s)| (s.order, id))
            .collect();
        hits.sort_unstable();
        hits.into_iter().map(|(_, id)| id).collect()
    }

    /// Returns matching listeners in listener ID order.
    pub(super) fn matching_listeners(&self, service: u32) -> Vec<u32> {
        let Some(s) = self.services.get(service) else {
            return vec![];
        };
        self.listeners
            .iter()
            .filter(|(_, l)| l.matches(s))
            .map(|(id, _)| id)
            .collect()
    }

    /// Creates an event and returns its ID, queue and payload for the caller to send.
    /// If the queue refuses the send, call [`Self::discard_event`].
    pub(super) fn stage_event(
        &mut self,
        listener: u32,
        service: u32,
    ) -> Option<(u32, u32, EventPayload)> {
        let (queue_id, handle, registered, announced_len) = {
            let l = self.listeners.get(listener)?;
            let s = self.services.get(service)?;
            if !l.matches(s) {
                return None;
            }
            (l.queue_id, l.handle, s.registered, s.announced_len())
        };
        let id = self.next_event_id;
        self.next_event_id = self.next_event_id.wrapping_add(1);
        let payload = EventPayload {
            source: SYS_CONFIG_EVENT_SOURCE_SERVICE,
            data1: u64::from(handle),
            data2: (u64::from(registered) << 32) | u64::from(id),
            data3: announced_len as u64,
        };
        let prior = self.events.insert(
            id,
            ConfigEvent {
                handle,
                listener,
                service,
                registered,
            },
        );
        // A live event ID can recur only if the counter wraps.
        debug_assert!(prior.is_none(), "config event {id:#x} minted twice");
        if let Some(mut l) = self.listeners.get_mut(listener) {
            l.delivered += 1;
        } else {
            // The lookup above found the listener. Event insertion leaves the listener table unchanged.
            debug_assert!(
                false,
                "config listener {listener:#x} vanished while staging"
            );
        }
        Some((id, queue_id, payload))
    }

    /// Undo [`Self::stage_event`] after the queue refused the send.
    pub(super) fn discard_event(&mut self, event: u32) {
        if let Some(ev) = self.events.remove(event) {
            if let Some(mut l) = self.listeners.get_mut(ev.listener) {
                l.delivered = l.delivered.saturating_sub(1);
            }
            self.collect_service(ev.service);
        }
    }

    /// Drops an unregistered service after its last event goes away.
    pub(super) fn collect_service(&mut self, service: u32) {
        let unreferenced = !self.events.values().any(|e| e.service == service);
        if unreferenced && self.services.get(service).is_some_and(|s| !s.registered) {
            self.services.remove(service);
        }
    }

    pub(super) fn remove_handle(&mut self, id: u32) -> bool {
        self.handles.remove(id).is_some()
    }

    /// Consumes the event even if the guest read returns a size or destination error.
    pub(super) fn consume_event(&mut self, event: u32) {
        if let Some(ev) = self.events.remove(event) {
            self.collect_service(ev.service);
        }
    }

    /// Removes a listener and discards its unread events.
    pub(super) fn remove_listener(&mut self, id: u32) -> bool {
        if self.listeners.remove(id).is_none() {
            return false;
        }
        let dropped: Vec<(u32, u32)> = self
            .events
            .iter()
            .filter(|(_, e)| e.listener == id)
            .map(|(ev, e)| (ev, e.service))
            .collect();
        for (ev, service) in dropped {
            self.events.remove(ev);
            self.collect_service(service);
        }
        true
    }

    /// Marks a service unregistered and keeps its record in the table.
    /// Returns `false` if the service is absent or already unregistered.
    pub(super) fn unregister(&mut self, id: u32) -> bool {
        match self.services.get_mut(id) {
            Some(mut s) if s.registered => {
                s.registered = false;
                true
            }
            _ => false,
        }
    }

    /// Builds the record from the service's current state. See [`ConfigEvent::registered`] for the queued state.
    pub(super) fn record(&self, event: u32) -> Option<Vec<u8>> {
        let ev = self.events.get(event)?;
        let s = self.services.get(ev.service)?;
        let mut out = Vec::with_capacity(s.announced_len());
        out.extend_from_slice(&ev.listener.to_be_bytes());
        out.extend_from_slice(&u32::from(s.registered).to_be_bytes());
        out.extend_from_slice(&s.service_id.to_be_bytes());
        out.extend_from_slice(&s.user_id.to_be_bytes());
        if s.registered {
            out.extend_from_slice(&s.verbosity.to_be_bytes());
            out.extend_from_slice(&(s.data.len() as u32).to_be_bytes());
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(&s.data);
            debug_assert_eq!(out.len(), s.announced_len());
        } else {
            debug_assert_eq!(out.len(), SYS_CONFIG_SERVICE_EVENT_UNREGISTERED_LEN);
        }
        Some(out)
    }

    /// Returns the config table's partial of the sync-state sum.
    pub(crate) fn sync_partial(&self) -> u128 {
        self.handles
            .partial()
            .wrapping_add(self.services.partial())
            .wrapping_add(self.listeners.partial())
            .wrapping_add(self.events.partial())
            .wrapping_add(self.counters_term())
    }

    /// Recomputes [`Self::sync_partial`] without the cached map partials.
    pub(crate) fn sync_partial_from_scratch(&self) -> u128 {
        self.handles
            .partial_from_scratch()
            .wrapping_add(self.services.partial_from_scratch())
            .wrapping_add(self.listeners.partial_from_scratch())
            .wrapping_add(self.events.partial_from_scratch())
            .wrapping_add(self.counters_term())
    }

    fn counters_term(&self) -> u128 {
        lanes::value_term(source::CONFIG_COUNTERS, 0, &self.next_event_id)
            .wrapping_add(lanes::value_term(
                source::CONFIG_COUNTERS,
                1,
                &self.next_order,
            ))
            .wrapping_add(lanes::value_term(
                source::CONFIG_COUNTERS,
                2,
                &u64::from(self.seeded),
            ))
    }
}

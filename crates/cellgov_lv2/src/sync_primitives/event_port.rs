//! Stores LV2 event ports and their queue bindings.
//! A port starts unbound and can send only while connected to a queue.
//! The caller supplies a queue id for a local port and a registered key for an IPC port.

use cellgov_mem::lanes::{source, LaneMap, LaneValue, ObjectLanes};

/// One event port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventPortEntry {
    port_type: u64,
    name: u64,
    queue: Option<u32>,
}

impl EventPortEntry {
    /// `SYS_EVENT_PORT_LOCAL` or `SYS_EVENT_PORT_IPC`.
    pub fn port_type(&self) -> u64 {
        self.port_type
    }

    /// Guest-supplied name; opaque to the model.
    pub fn name(&self) -> u64 {
        self.name
    }

    /// Bound queue id, `None` while unconnected.
    pub fn queue(&self) -> Option<u32> {
        self.queue
    }
}

/// Why a connect was refused. Variants map 1:1 onto the errno the
/// dispatch arm returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EventPortConnectError {
    /// -> `CELL_ESRCH`.
    #[error("no event port with that id")]
    UnknownPort,
    /// -> `CELL_EINVAL`.
    #[error("port type does not permit this connect form")]
    WrongType,
    /// -> `CELL_EISCONN`.
    #[error("port is already connected to a queue")]
    AlreadyConnected,
}

/// Why a disconnect was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EventPortDisconnectError {
    /// -> `CELL_ESRCH`.
    #[error("no event port with that id")]
    UnknownPort,
    /// -> `CELL_ENOTCONN`.
    #[error("port is not connected to a queue")]
    NotConnected,
}

/// Why a destroy was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EventPortDestroyError {
    /// -> `CELL_ESRCH`.
    #[error("no event port with that id")]
    UnknownPort,
    /// -> `CELL_EISCONN`.
    #[error("port is still connected to a queue")]
    Connected,
}

/// Every live event port, keyed by kernel id.
#[derive(Debug, Clone)]
pub struct EventPortTable {
    ports: LaneMap<u32, EventPortEntry>,
}

impl Default for EventPortTable {
    fn default() -> Self {
        Self {
            ports: LaneMap::new(source::EVENT_PORT, u64::from),
        }
    }
}

impl LaneValue for EventPortEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.port_type);
        lanes.lane(2, 0, self.name);
        lanes.lane(3, 0, u64::from(self.queue.is_some()));
        lanes.lane(4, 0, self.queue.map_or(0, u64::from));
    }
}

impl EventPortTable {
    /// An empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Supply a unique id from `Lv2Host::alloc_id`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if the id is already in the table.
    pub fn create_with_id(&mut self, id: u32, port_type: u64, name: u64) {
        let prior = self.ports.insert(
            id,
            EventPortEntry {
                port_type,
                name,
                queue: None,
            },
        );
        debug_assert!(
            prior.is_none(),
            "event port id {id} already in table; alloc_id collision",
        );
    }

    /// `None` when no port carries `id`.
    pub fn lookup(&self, id: u32) -> Option<&EventPortEntry> {
        self.ports.get(id)
    }

    /// True when no ports are live.
    pub fn is_empty(&self) -> bool {
        self.ports.is_empty()
    }

    /// The table's partial of the sync-state sum.
    pub fn sync_partial(&self) -> u128 {
        self.ports.partial()
    }

    /// [`Self::sync_partial`] computed from every entry.
    pub fn sync_partial_from_scratch(&self) -> u128 {
        self.ports.partial_from_scratch()
    }

    /// Binds the port to an existing queue.
    /// Resolve the queue id before calling this method.
    ///
    /// # Errors
    ///
    /// Checks these conditions in order.
    ///
    /// - [`EventPortConnectError::UnknownPort`] if the id is unknown.
    /// - [`EventPortConnectError::WrongType`] if the port type differs from `required_type`.
    /// - [`EventPortConnectError::AlreadyConnected`] if the port already has a binding.
    ///
    /// A refusal preserves the existing binding.
    pub fn connect(
        &mut self,
        id: u32,
        queue_id: u32,
        required_type: u64,
    ) -> Result<(), EventPortConnectError> {
        let mut port = self
            .ports
            .get_mut(id)
            .ok_or(EventPortConnectError::UnknownPort)?;
        if port.port_type != required_type {
            return Err(EventPortConnectError::WrongType);
        }
        if port.queue.is_some() {
            return Err(EventPortConnectError::AlreadyConnected);
        }
        port.queue = Some(queue_id);
        Ok(())
    }

    /// Disconnects the port from its queue.
    ///
    /// # Errors
    ///
    /// - [`EventPortDisconnectError::UnknownPort`] if the id is unknown.
    /// - [`EventPortDisconnectError::NotConnected`] if the port has no binding.
    pub fn disconnect(&mut self, id: u32) -> Result<(), EventPortDisconnectError> {
        let mut port = self
            .ports
            .get_mut(id)
            .ok_or(EventPortDisconnectError::UnknownPort)?;
        if port.queue.take().is_none() {
            return Err(EventPortDisconnectError::NotConnected);
        }
        Ok(())
    }

    /// Destroys a disconnected port.
    ///
    /// # Errors
    ///
    /// - [`EventPortDestroyError::UnknownPort`] if the id is unknown.
    /// - [`EventPortDestroyError::Connected`] if the port still has a binding.
    pub fn destroy(&mut self, id: u32) -> Result<(), EventPortDestroyError> {
        match self.ports.get(id) {
            None => Err(EventPortDestroyError::UnknownPort),
            Some(port) if port.queue.is_some() => Err(EventPortDestroyError::Connected),
            Some(_) => {
                self.ports.remove(id);
                Ok(())
            }
        }
    }

    /// Drops every binding to `queue_id`.
    ///
    /// The queue-destroy arm calls this to clear port references to the removed queue.
    /// This method scans the port table in O(n) time.
    pub fn unbind_queue(&mut self, queue_id: u32) {
        self.ports.for_each_mut(|_, port| {
            if port.queue == Some(queue_id) {
                port.queue = None;
            }
        });
    }
}

#[cfg(test)]
#[path = "tests/event_port_tests.rs"]
mod tests;

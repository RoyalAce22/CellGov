//! Hypercalls 18 and 19, `construct_event_receive_port` and
//! `destruct_event_receive_port`, and the event receive ports that the
//! hypervisor keeps for the partition.
//!
//! lv1 frees the id of a destroyed port at a time that CellGov does not
//! know. So the hypervisor keeps that id as released, and hashes it.
//!
//! lv1 reads no input register, and keeps no thread in the port it
//! constructs. So the hypervisor keys each port by its id alone.
//!
//! lv1 takes the port id from the partition's object table, and later
//! interrupt calls look the port up by that id; see
//! [`cellgov_ps3_abi::lv1::event_port`]. So the hypervisor keeps each
//! port, and hashes it.
//!
//! lv1 constructs each irq outlet of a logical SPE with the port
//! constructor, and `connect_irq_plug_ext` connects an outlet as it
//! connects a port; see [`cellgov_ps3_abi::lv1::spe`]. So the state also
//! keeps the outlets, apart from the ports, and hashes them.
//!
//! An event sets the pending byte of a port or irq outlet, and a later
//! call reads it; see [`cellgov_ps3_abi::lv1::send_event`].
//! `end_of_interrupt_ext` clears it; see
//! [`cellgov_ps3_abi::lv1::end_of_interrupt`]. So the state keeps the
//! ports and irq outlets with a pending event, and hashes them.
//!
//! Console captures give the port id of each call of the GameOS kernel's
//! boot, by the call's hardware thread, its `sc` address and its place
//! among the calls there. So the handler reads
//! [`HypercallRequest::thread`], [`HypercallRequest::pc`] and the ports,
//! irq outlets, logical SPEs and address spaces that the hypervisor holds,
//! although lv1 reads neither the thread nor the address.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::{CONSTRUCT_EVENT_RECEIVE_PORT, DESTRUCT_EVENT_RECEIVE_PORT};
use cellgov_ps3_abi::lv1::event_port::{
    event_receive_port_handler, game_os_port_ids, EVENT_PORT_DESTRUCT_NO_ENTRY_R3,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::bitmap::IrqStateBitmapKey;
use super::irq_plug::PlugState;
use super::object_table::{CapturedIdRefusal, ObjectTable};
use super::raise;
use super::{
    InterruptChange, EVENT_RECEIVE_PORT_SOURCE, IRQ_OUTLET_SOURCE, PENDING_EVENT_SOURCE,
    RELEASED_ID_SOURCE,
};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::group::network::NetworkState;
use crate::group::spe::TransitionNotifierState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[
    Hypercall {
        number: CONSTRUCT_EVENT_RECEIVE_PORT,
        name: "construct_event_receive_port",
        cost: None,
        handler: |request, input| {
            let table = ObjectTable {
                ports: input.groups.interrupt().ports(),
                spes: input.groups.spe().spes(),
                spaces: input.groups.memory().spaces(),
            };
            construct_port(request, input.firmware, table)
        },
    },
    Hypercall {
        number: DESTRUCT_EVENT_RECEIVE_PORT,
        name: "destruct_event_receive_port",
        cost: None,
        handler: |request, input| {
            destruct_port(
                request,
                input.firmware,
                &DestructState {
                    plug: PlugState::of(input),
                    notifiers: input.groups.spe().notifiers(),
                    network: input.groups.network(),
                    devices: input.groups.device_bus(),
                    uart_outlet: input.groups.uart().irq().map(|irq| irq.outlet),
                },
            )
        },
    },
];

/// One event receive port or irq outlet that the hypervisor constructed.
///
/// `connect_irq_plug_ext` sets the connection and the plug; see
/// [`cellgov_ps3_abi::lv1::irq_plug`]. A connected port holds the plug
/// slot of its thread. No other call that CellGov answers fills a plug
/// slot, so the ports and the outlets give each thread's plug table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventReceivePort {
    /// The id in the partition's object table.
    pub id: u64,
    /// The thread whose plug table the port's +128 names, or `None` for
    /// no connection.
    pub connection: Option<IrqStateBitmapKey>,
    /// The plug at +144 of the port.
    ///
    /// A connect step sets it even when it fails because the plug holds
    /// another port. lv1 reads it only for a connected port.
    pub plug: u8,
}

impl EventReceivePort {
    /// The port with the id `id` as lv1's constructor leaves it: no
    /// connection, and plug 0.
    pub const fn new(id: u64) -> Self {
        Self {
            id,
            connection: None,
            plug: 0,
        }
    }
}

/// These fields:
/// - field 1: the port id;
/// - field 2: 1 for a connection;
/// - fields 3 and 4: the logical PPE id and the thread of the connection;
/// - field 5: the plug.
impl LaneValue for EventReceivePort {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.id);
        if let Some(key) = self.connection {
            lanes.lane(2, 0, 1);
            lanes.lane(3, 0, key.ppe_id);
            lanes.lane(4, 0, u64::from(key.thread));
        }
        lanes.lane(5, 0, u64::from(self.plug));
    }
}

/// A port or irq outlet with a pending event, or a released id. Field 1
/// is the id.
struct IdObject(u64);

impl LaneValue for IdObject {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.0);
    }
}

/// The partition's event receive ports and its irq outlets, each by its
/// id, the ports and outlets that hold a pending event, and the released
/// ids.
///
/// `set_spe_transition_notifier` takes a port and refuses an outlet, so
/// the state keeps the two apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventReceivePortState {
    ports: BTreeMap<u64, EventReceivePort>,
    outlets: BTreeMap<u64, EventReceivePort>,
    /// The id of each port or outlet whose pending byte at +149 is set.
    pending: BTreeSet<u64>,
    /// The id of each irq outlet or port that a destruct call destroyed.
    ///
    /// lv1 clears the object table's slot of the id, but frees the id at
    /// a later time that CellGov does not know; see
    /// [`cellgov_ps3_abi::lv1::io_irq_outlet`]. So the id is neither held
    /// nor free.
    released: BTreeSet<u64>,
}

impl EventReceivePortState {
    /// Each port, by its id.
    pub fn ports(&self) -> &BTreeMap<u64, EventReceivePort> {
        &self.ports
    }

    /// The port with the id `id`, or `None` when the hypervisor did not
    /// construct it.
    pub fn port(&self, id: u64) -> Option<&EventReceivePort> {
        self.ports.get(&id)
    }

    /// Each irq outlet, by its id.
    pub fn outlets(&self) -> &BTreeMap<u64, EventReceivePort> {
        &self.outlets
    }

    /// The irq outlet with the id `id`, or `None` when the hypervisor did
    /// not construct it.
    pub fn outlet(&self, id: u64) -> Option<&EventReceivePort> {
        self.outlets.get(&id)
    }

    /// The port or irq outlet that the plug `plug` of the thread `thread`
    /// holds, or `None` when the plug is free.
    pub fn port_on_plug(&self, thread: IrqStateBitmapKey, plug: u8) -> Option<&EventReceivePort> {
        self.ports
            .values()
            .chain(self.outlets.values())
            .find(|port| port.connection == Some(thread) && port.plug == plug)
    }

    /// Keeps `port`.
    pub(crate) fn construct(&mut self, port: EventReceivePort) {
        self.ports.insert(port.id, port);
    }

    /// Keeps `port` in place of the port with its id, which a connect or
    /// disconnect step changed.
    pub(crate) fn connect(&mut self, port: EventReceivePort) {
        self.ports.insert(port.id, port);
    }

    /// Keeps the irq outlet `outlet`.
    pub(crate) fn construct_outlet(&mut self, outlet: EventReceivePort) {
        self.outlets.insert(outlet.id, outlet);
    }

    /// Keeps `outlet` in place of the irq outlet with its id, which a
    /// connect or disconnect step changed.
    pub(crate) fn connect_outlet(&mut self, outlet: EventReceivePort) {
        self.outlets.insert(outlet.id, outlet);
    }

    /// Whether the port or irq outlet with the id `id` holds a pending
    /// event.
    pub fn is_pending(&self, id: u64) -> bool {
        self.pending.contains(&id)
    }

    /// Sets the pending byte of the port or irq outlet with the id `id`.
    pub(crate) fn set_pending(&mut self, id: u64) {
        self.pending.insert(id);
    }

    /// Clears the pending byte of the port or irq outlet with the id `id`.
    pub(crate) fn clear_pending(&mut self, id: u64) {
        self.pending.remove(&id);
    }

    /// Whether a destruct call released the id `id`, so that the id is
    /// neither held nor free.
    pub fn is_released(&self, id: u64) -> bool {
        self.released.contains(&id)
    }

    /// Each released id, ascending.
    pub fn released(&self) -> &BTreeSet<u64> {
        &self.released
    }

    /// Removes the irq outlet with the id `id` and its pending event, and
    /// keeps `id` as released.
    pub(crate) fn destruct_outlet(&mut self, id: u64) {
        let outlet = self.outlets.remove(&id);
        debug_assert!(outlet.is_some(), "a destruct of no outlet {id}");
        self.pending.remove(&id);
        self.released.insert(id);
    }

    /// Keeps `id` as released: the id of an object of another group, such
    /// as a logical SPE, that a destruct call destroyed.
    pub(crate) fn release(&mut self, id: u64) {
        debug_assert!(
            !self.ports.contains_key(&id) && !self.outlets.contains_key(&id),
            "a release of id {id}, which a port or an outlet holds"
        );
        self.released.insert(id);
    }

    /// Removes the port with the id `id` and its pending event, and keeps
    /// `id` as released.
    pub(crate) fn destruct_port(&mut self, id: u64) {
        let port = self.ports.remove(&id);
        debug_assert!(port.is_some(), "a destruct of no port {id}");
        self.pending.remove(&id);
        self.released.insert(id);
    }

    /// The sync-state terms of the ports, the irq outlets, the pending
    /// events and the released ids.
    ///
    /// The objects are of these lane sources:
    /// - each port is one object of `EVENT_RECEIVE_PORT_SOURCE`;
    /// - each outlet is one object of `IRQ_OUTLET_SOURCE`;
    /// - each port or outlet with a pending event is one object of
    ///   `PENDING_EVENT_SOURCE`;
    /// - each released id is one object of `RELEASED_ID_SOURCE`.
    ///
    /// Each object's key is its index in id order. A state with none of
    /// these objects adds no term.
    pub fn sync_term(&self) -> u128 {
        let term = |source: u8, objects: &BTreeMap<u64, EventReceivePort>| {
            (0u64..)
                .zip(objects.values())
                .fold(0u128, |sum, (index, object)| {
                    sum.wrapping_add(lanes::value_term(source, index, object))
                })
        };
        let ids = |source: u8, ids: &BTreeSet<u64>| {
            (0u64..).zip(ids).fold(0u128, |sum, (index, &id)| {
                sum.wrapping_add(lanes::value_term(source, index, &IdObject(id)))
            })
        };
        term(EVENT_RECEIVE_PORT_SOURCE, &self.ports)
            .wrapping_add(term(IRQ_OUTLET_SOURCE, &self.outlets))
            .wrapping_add(ids(PENDING_EVENT_SOURCE, &self.pending))
            .wrapping_add(ids(RELEASED_ID_SOURCE, &self.released))
    }
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// Hypercall 18: a new event receive port, with its id in r4 and r5 to r10 cleared.
///
/// The answer carries the port, and the hypervisor keeps it. lv1 gives
/// the port the first free id of the partition's object table, so the
/// partition's other objects decide that id. Console captures give the
/// ids of the calls at the call's hardware thread and `sc` address, in
/// the order of the calls. CellGov answers the first of those ids that
/// the hypervisor does not hold. The ids ascend in the order of the
/// calls, so that id is the lowest free id among them.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives a port id for the thread and the address at
///   `firmware`;
/// - no source gives the object ids held before the kernel's first port
///   call at `firmware`;
/// - the hypervisor already holds a port, an irq outlet, a logical SPE or an
///   address space with each of those ids;
/// - an object id below the answered id is free, so lv1 would give the
///   call that lower id; see [`ObjectTable::check_captured`];
/// - a destruct call released the answered id or a lower id.
pub(crate) fn construct_port(
    request: &HypercallRequest,
    firmware: Option<&str>,
    table: ObjectTable<'_>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| event_receive_port_handler(fw).is_some()) else {
        return refuse(
            request,
            "an event receive port call at a firmware whose lv1 handler is not read",
        );
    };
    let mut ids = request
        .thread
        .into_iter()
        .flat_map(|thread| game_os_port_ids(firmware, thread, request.pc))
        .peekable();
    if ids.peek().is_none() {
        return refuse(
            request,
            "an event receive port call whose port id no source gives for its thread and address",
        );
    }
    let held = "an event receive port call whose port id the hypervisor already holds";
    let Some(id) = ids.find(|&id| !table.holds(id)) else {
        return refuse(request, held);
    };
    match table.check_captured(firmware, id) {
        Ok(()) => {}
        Err(CapturedIdRefusal::NoHeldIdSource) => {
            return refuse(
                request,
                "an event receive port call at a firmware whose held object ids no source gives",
            )
        }
        Err(CapturedIdRefusal::Held) => return refuse(request, held),
        Err(CapturedIdRefusal::LowerFree) => {
            return refuse(
                request,
                "an event receive port call while a lower object id is free, so lv1 would give it that id",
            )
        }
        Err(CapturedIdRefusal::Released) => {
            return refuse(
                request,
                "an event receive port call at or above a released object id, which lv1 frees at an unknown time",
            )
        }
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [id]);
    answer.push_change(InterruptChange::PortConstructed(EventReceivePort::new(id)));
    HypercallDisposition::Answered(answer)
}

/// The state that the hypervisor holds for a port destruct.
pub(crate) struct DestructState<'a> {
    /// The ports, the other objects of the object table, the bitmaps and
    /// the storage that holds them.
    pub plug: PlugState<'a>,
    /// The transition notifier of each logical SPE.
    pub notifiers: &'a TransitionNotifierState,
    /// The network device's connected port.
    pub network: &'a NetworkState,
    /// The connected port of the storage bus and of each storage device.
    pub devices: &'a DeviceBusState,
    /// The irq outlet of the virtual UART.
    pub uart_outlet: Option<u64>,
}

/// Hypercall 19: destroys the event receive port r3.
///
/// The answer clears r4 to r10. It carries these changes, in lv1's order:
/// - for a connected port, lv1's clear of the plug's bit; see
///   [`raise::clear`];
/// - the removal of the port, whose id the hypervisor keeps as released.
///
/// See [`cellgov_ps3_abi::lv1::event_port`] for lv1's steps. r3 gets
/// [`EVENT_PORT_DESTRUCT_NO_ENTRY_R3`], with r4 to r10 cleared, when r3
/// names one of these:
/// - an irq outlet;
/// - the logical PPE, a logical SPE or an address space;
/// - a released id.
///
/// The model assumes that the lists at +112 and +152 of the port are
/// empty. No call that CellGov answers puts an entry on them for a port.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - the port is the port of a transition notifier; no image read shows
///   whether lv1 links the notifier to the port;
/// - `connect_interrupt_event_receive_port` connected the port; lv1 keeps
///   that connection, and its later answers depend on the reference count;
/// - no storage holds the status doubleword of the plug.
pub(crate) fn destruct_port(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &DestructState<'_>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| event_receive_port_handler(fw).is_some()) else {
        return refuse(
            request,
            "an event receive port destruct at a firmware whose lv1 handler is not read",
        );
    };
    let id = request.r(3);
    let plug = &state.plug;
    let Some(&port) = plug.ports.port(id) else {
        let spe_outlet = plug.spes.owns_outlet(firmware, id);
        let other_object = plug.ports.outlet(id).is_some()
            || plug.ports.is_released(id)
            || state.uart_outlet == Some(id)
            || spe_outlet
            || game_os_logical_ppe_id(firmware) == Some(id)
            || plug.spaces.space(id).is_some()
            || plug.spes.spe(id).is_some();
        if other_object {
            return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
                EVENT_PORT_DESTRUCT_NO_ENTRY_R3,
                [],
            ));
        }
        return refuse(
            request,
            "an event receive port destruct whose port id names no object CellGov holds",
        );
    };
    if state
        .notifiers
        .notifiers()
        .values()
        .any(|notifier| notifier.port == id)
    {
        return refuse(
            request,
            "an event receive port destruct of a transition notifier's port, whose link to the port lv1's image read does not show",
        );
    }
    let connected = state.network.interrupt_port() == Some(id)
        || state.devices.storage_bus_port() == Some(id)
        || state
            .devices
            .storage_device_ports()
            .any(|slot| slot.port == id);
    if connected {
        return refuse(
            request,
            "an event receive port destruct of a port that connect_interrupt_event_receive_port connected, which lv1 leaves connected",
        );
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    if let Some(key) = port.connection {
        if let Err(error) = raise::clear(
            request,
            plug.bitmaps,
            plug.storage,
            key,
            port.plug,
            &mut answer,
        ) {
            return error.refusal(request);
        }
    }
    answer.push_change(InterruptChange::PortDestructed(id));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/event_port_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/event_port_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/event_port_boot_order_tests.rs"]
mod boot_order_tests;

#[cfg(test)]
#[path = "tests/event_port_spe_tests.rs"]
mod spe_tests;

#[cfg(test)]
#[path = "tests/event_port_outlet_hash_tests.rs"]
mod outlet_hash_tests;

#[cfg(test)]
#[path = "tests/event_port_record_start_tests.rs"]
mod record_start_tests;

#[cfg(test)]
#[path = "tests/event_port_storage_tests.rs"]
mod storage_tests;

#[cfg(test)]
#[path = "tests/event_port_storage_device_tests.rs"]
mod storage_device_tests;

#[cfg(test)]
#[path = "tests/event_port_lower_id_tests.rs"]
mod lower_id_tests;

#[cfg(test)]
#[path = "tests/event_port_destruct_tests.rs"]
mod destruct_tests;

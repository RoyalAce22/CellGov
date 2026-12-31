//! The interrupt group's registration, its state and the changes an
//! answer carries to it.

use cellgov_mem::scheme::{HashedSurface, Stamp};
use cellgov_time::GuestTicks;

use super::bitmap::{
    self, IrqStateBitmapRegistration, IrqStateBitmapState, IrqStateBitmapStorage, StatusShadowWrite,
};
use super::event_port::{self, EventReceivePort, EventReceivePortState};
use super::io_irq_outlet::{self, IoIrqBinding, IoIrqBindingState};
use super::mask_history::MaskStore;
use super::pause::{self, PausedThread, PausedThreadState};
use super::{end_of_interrupt, irq_plug, mask, send_event};
use crate::group::state::StateChange;
use crate::group::table::Group;

/// The interrupt group's registration.
pub(crate) const GROUP: Group = Group {
    name: "interrupt",
    hypercalls: &[
        bitmap::HYPERCALLS,
        end_of_interrupt::HYPERCALLS,
        event_port::HYPERCALLS,
        io_irq_outlet::HYPERCALLS,
        irq_plug::HYPERCALLS,
        mask::HYPERCALLS,
        pause::HYPERCALLS,
        send_event::HYPERCALLS,
    ],
    lanes: &[81..=82, 144..=159],
    hashed_surfaces: &[
        HashedSurface {
            name: "the mask doublewords with stores that guest time did not reach",
            source: Some(MASK_HISTORY_SOURCE),
            stamp: Stamp::Version(55),
        },
        HashedSurface {
            name: "the interrupt state bitmaps",
            source: Some(IRQ_STATE_BITMAP_SOURCE),
            stamp: Stamp::Version(24),
        },
        HashedSurface {
            name: "the event receive ports",
            source: Some(EVENT_RECEIVE_PORT_SOURCE),
            stamp: Stamp::Version(25),
        },
        HashedSurface {
            name: "the plug connection of each event receive port",
            source: Some(EVENT_RECEIVE_PORT_SOURCE),
            stamp: Stamp::Version(26),
        },
        HashedSurface {
            name: "the irq outlets of the logical SPEs and their plug connections",
            source: Some(IRQ_OUTLET_SOURCE),
            stamp: Stamp::Version(28),
        },
        HashedSurface {
            name: "the irq outlet of the virtual UART and its plug connection",
            source: Some(IRQ_OUTLET_SOURCE),
            stamp: Stamp::Version(29),
        },
        HashedSurface {
            name: "the irq outlets of device interrupts and their plug connections",
            source: Some(IRQ_OUTLET_SOURCE),
            stamp: Stamp::Version(38),
        },
        HashedSurface {
            name: "the irq outlets of the GPU open and of the GPU contexts, and their plug connections",
            source: Some(IRQ_OUTLET_SOURCE),
            stamp: Stamp::Version(38),
        },
        HashedSurface {
            name: "the irq outlet bound to each device interrupt id",
            source: Some(IO_IRQ_BINDING_SOURCE),
            stamp: Stamp::Version(39),
        },
        HashedSurface {
            name: "the paused PPE hardware threads and their decrementer wake flags",
            source: Some(PAUSED_THREAD_SOURCE),
            stamp: Stamp::Version(28),
        },
        HashedSurface {
            name: "the decrementer expiry of each paused PPE hardware thread",
            source: Some(PAUSED_THREAD_SOURCE),
            stamp: Stamp::Version(52),
        },
        HashedSurface {
            name: "the event receive ports with a pending event",
            source: Some(PENDING_EVENT_SOURCE),
            stamp: Stamp::Version(29),
        },
        HashedSurface {
            name: "the irq outlets with a pending event",
            source: Some(PENDING_EVENT_SOURCE),
            stamp: Stamp::Version(30),
        },
        HashedSurface {
            name: "the status shadows of the logical PPE threads",
            source: Some(IRQ_STATUS_SHADOW_SOURCE),
            stamp: Stamp::Version(29),
        },
        HashedSurface {
            name: "the released ids of destroyed irq outlets and event receive ports",
            source: Some(RELEASED_ID_SOURCE),
            stamp: Stamp::Version(42),
        },
        HashedSurface {
            name: "the released ids of destroyed logical SPEs",
            source: Some(RELEASED_ID_SOURCE),
            stamp: Stamp::Version(42),
        },
        HashedSurface {
            name: "the real address of each interrupt state bitmap in an allocated region",
            source: Some(IRQ_STATE_BITMAP_STORAGE_SOURCE),
            stamp: Stamp::Version(51),
        },
    ],
};

/// The lane source of the interrupt state bitmaps registered with the
/// hypervisor, one object per logical PPE thread in key order.
pub(crate) const IRQ_STATE_BITMAP_SOURCE: u8 = 81;

/// The lane source of the event receive ports the hypervisor
/// constructed, one object per port in id order.
pub(crate) const EVENT_RECEIVE_PORT_SOURCE: u8 = 82;

/// The lane source of the irq outlets of the logical SPEs, the virtual
/// UART, the device interrupts and the GPU, one object per outlet in id
/// order.
pub(crate) const IRQ_OUTLET_SOURCE: u8 = 144;

/// The lane source of the PPE hardware threads that lv1 paused, one
/// object per thread in thread order.
pub(crate) const PAUSED_THREAD_SOURCE: u8 = 145;

/// The lane source of the event receive ports and irq outlets with a
/// pending event, one object per id in id order.
pub(crate) const PENDING_EVENT_SOURCE: u8 = 146;

/// The lane source of the status shadows with a set bit, one object per
/// logical PPE thread in key order.
pub(crate) const IRQ_STATUS_SHADOW_SOURCE: u8 = 147;

/// The lane source of the bindings of device interrupt ids to irq
/// outlets, one object per binding in interrupt id order.
pub(crate) const IO_IRQ_BINDING_SOURCE: u8 = 148;

/// The lane source of the ids that a destruct call released, one object
/// per id in id order.
pub(crate) const RELEASED_ID_SOURCE: u8 = 149;

/// The lane source of the real addresses of the interrupt state bitmaps
/// in allocated regions, one object per logical PPE thread in key order.
pub(crate) const IRQ_STATE_BITMAP_STORAGE_SOURCE: u8 = 150;

/// The lane source of the mask doublewords with stores that guest time did
/// not reach, one object per doubleword in address order.
pub(crate) const MASK_HISTORY_SOURCE: u8 = 151;

/// The interrupt group's state.
///
/// The state holds:
/// - the interrupt state bitmaps, the status shadows and the history of the
///   mask doublewords;
/// - the event receive ports, the irq outlets, the pending events and
///   the released ids;
/// - the irq outlet bound to each device interrupt id;
/// - the paused threads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InterruptGroupState {
    bitmaps: IrqStateBitmapState,
    ports: EventReceivePortState,
    bindings: IoIrqBindingState,
    paused: PausedThreadState,
}

impl InterruptGroupState {
    /// The interrupt state bitmap that each logical PPE thread
    /// registered, and the status shadow of each thread.
    pub fn bitmaps(&self) -> &IrqStateBitmapState {
        &self.bitmaps
    }

    /// The partition's event receive ports, irq outlets, pending events
    /// and released ids.
    pub fn ports(&self) -> &EventReceivePortState {
        &self.ports
    }

    /// The irq outlet bound to each device interrupt id.
    pub fn bindings(&self) -> &IoIrqBindingState {
        &self.bindings
    }

    /// The PPE hardware threads that lv1 paused.
    pub fn paused(&self) -> &PausedThreadState {
        &self.paused
    }

    /// Applies `change`.
    pub(crate) fn apply(&mut self, change: InterruptChange) {
        match change {
            InterruptChange::BitmapRegistered(registration) => self.bitmaps.register(registration),
            InterruptChange::BitmapStored(storage) => self.bitmaps.store(storage),
            InterruptChange::PortConstructed(port) => self.ports.construct(port),
            InterruptChange::PlugConnect(port) => self.ports.connect(port),
            InterruptChange::OutletConstructed(outlet) => self.ports.construct_outlet(outlet),
            InterruptChange::OutletPlugConnect(outlet) => self.ports.connect_outlet(outlet),
            InterruptChange::PlugDisconnect(port) => self.ports.connect(port),
            InterruptChange::OutletPlugDisconnect(outlet) => self.ports.connect_outlet(outlet),
            InterruptChange::OutletBound(binding) => self.bindings.bind(binding),
            InterruptChange::OutletUnbound(binding) => self.bindings.unbind(binding),
            InterruptChange::OutletDestructed(id) => self.ports.destruct_outlet(id),
            InterruptChange::PortDestructed(id) => self.ports.destruct_port(id),
            InterruptChange::IdReleased(id) => self.ports.release(id),
            InterruptChange::ThreadPaused(paused) => self.paused.pause(paused),
            InterruptChange::EventPending(id) => self.ports.set_pending(id),
            InterruptChange::EventCleared(id) => self.ports.clear_pending(id),
            InterruptChange::StatusShadow(write) => self.bitmaps.write_shadow(write),
            InterruptChange::ThreadWoken(thread) => self.paused.wake(thread),
            // lv1 keeps no record of an interprocessor interrupt.
            InterruptChange::ThreadSignalled(_) => {}
            InterruptChange::MaskStored(store) => self.bitmaps.keep_mask_store(store),
            InterruptChange::MasksReached(tick) => self.bitmaps.reach_masks(tick),
        }
    }

    /// The state after the interrupt changes in `changes`, in order.
    pub(crate) fn after(&self, changes: &[StateChange]) -> Self {
        let mut after = self.clone();
        for change in changes {
            if let StateChange::Interrupt(change) = change {
                after.apply(**change);
            }
        }
        after
    }

    /// The sync-state terms of the bitmaps, the ports, the irq outlets, the
    /// pending events, the released ids, the bindings and the paused
    /// threads.
    pub fn sync_term(&self) -> u128 {
        self.bitmaps
            .sync_term()
            .wrapping_add(self.ports.sync_term())
            .wrapping_add(self.bindings.sync_term())
            .wrapping_add(self.paused.sync_term())
    }
}

/// A change to the partition's interrupt state that an answer, a store of the
/// partition or the advance of guest time gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterruptChange {
    /// The call registered this interrupt state bitmap.
    BitmapRegistered(IrqStateBitmapRegistration),
    /// The bitmap that the call registered lies in an allocated region, at
    /// this real address. The change follows [`Self::BitmapRegistered`].
    BitmapStored(IrqStateBitmapStorage),
    /// The call constructed this event receive port.
    PortConstructed(EventReceivePort),
    /// The call's connect step left the port with this id in this state:
    /// a new plug, and a connection when the plug was free.
    PlugConnect(EventReceivePort),
    /// The call constructed this irq outlet of a logical SPE, of the
    /// virtual UART, of a device interrupt or of the GPU.
    OutletConstructed(EventReceivePort),
    /// The call's connect step left the irq outlet with this id in this
    /// state, as [`Self::PlugConnect`] leaves a port.
    OutletPlugConnect(EventReceivePort),
    /// The call's disconnect step left the port with this id in this state:
    /// no connection, and its plug.
    PlugDisconnect(EventReceivePort),
    /// The call's disconnect step left the irq outlet with this id in this
    /// state, as [`Self::PlugDisconnect`] leaves a port.
    OutletPlugDisconnect(EventReceivePort),
    /// The call bound an irq outlet to a device interrupt id.
    OutletBound(IoIrqBinding),
    /// The call removed this binding of an irq outlet to a device
    /// interrupt id.
    OutletUnbound(IoIrqBinding),
    /// The call destroyed the irq outlet with this id, and released the
    /// id.
    OutletDestructed(u64),
    /// The call destroyed the event receive port with this id, and
    /// released the id.
    PortDestructed(u64),
    /// The call destroyed an object of another group, a logical SPE, with
    /// this id, and released the id.
    IdReleased(u64),
    /// The call paused this thread.
    ThreadPaused(PausedThread),
    /// The call set the pending byte of the port or irq outlet with this
    /// id.
    EventPending(u64),
    /// The call cleared the pending byte of the port or irq outlet with
    /// this id.
    EventCleared(u64),
    /// The call left this doubleword in a thread's status shadow.
    StatusShadow(StatusShadowWrite),
    /// lv1 cleared the pause flag of this paused hardware thread, which
    /// ends its pause. The thread then returns from `pause`.
    ThreadWoken(u8),
    /// lv1 sent this running hardware thread an interprocessor interrupt.
    /// The thread then takes the interrupt into lv1's handler.
    ThreadSignalled(u8),
    /// A step of the partition stored to a doubleword that holds a mask. No
    /// answer carries this change.
    MaskStored(MaskStore),
    /// Guest time reached this tick for each reader of a mask. No answer
    /// carries this change.
    MasksReached(GuestTicks),
}

impl From<InterruptChange> for StateChange {
    fn from(change: InterruptChange) -> Self {
        StateChange::Interrupt(Box::new(change))
    }
}

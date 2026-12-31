//! The interrupt delivery hypercalls.
//!
//! They cover these subjects:
//! - the interrupt state bitmaps and their masks;
//! - the event receive ports, the irq outlets and the plugs that connect
//!   them;
//! - the irq outlets of device interrupts;
//! - the pause of a thread until an interrupt;
//! - the events that the partition sends on its ports;
//! - the end of the interrupt on a plug.

pub(crate) mod bitmap;
pub(crate) mod end_of_interrupt;
pub(crate) mod event_port;
mod held_back;
pub(crate) mod io_irq_outlet;
pub(crate) mod irq_plug;
pub(crate) mod mask;
pub(crate) mod mask_history;
pub(crate) mod object_table;
pub(crate) mod pause;
pub(crate) mod raise;
mod registration;
pub(crate) mod send_event;

pub use registration::{InterruptChange, InterruptGroupState};
pub(crate) use registration::{
    EVENT_RECEIVE_PORT_SOURCE, GROUP, IO_IRQ_BINDING_SOURCE, IRQ_OUTLET_SOURCE,
    IRQ_STATE_BITMAP_SOURCE, IRQ_STATE_BITMAP_STORAGE_SOURCE, IRQ_STATUS_SHADOW_SOURCE,
    MASK_HISTORY_SOURCE, PAUSED_THREAD_SOURCE, PENDING_EVENT_SOURCE, RELEASED_ID_SOURCE,
};

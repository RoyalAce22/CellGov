//! The network device hypercalls.
//!
//! The group answers these calls for the network device, device 0 of
//! bus 1:
//! - `net_set_interrupt_status_indicator`, whose indicator the state
//!   holds;
//! - `connect_interrupt_event_receive_port`, whose port the state holds;
//! - `disconnect_interrupt_event_receive_port`, which removes that port;
//! - `net_control`, for the requests that give the MAC address and a VLAN
//!   id;
//! - `net_set_interrupt_mask`, whose mask the state holds.
//!
//! `connect_interrupt_event_receive_port` also connects a port to the
//! storage bus object, device -1 of bus 4, and to each device of the
//! firmware's storage bus table. The device bus state holds those ports,
//! and `disconnect_interrupt_event_receive_port` removes them.
//!
//! The device bus group's `close_device` of the network device carries
//! [`NetworkChange::TornDown`], and its `open_device` carries
//! [`NetworkChange::SetUp`]. After that close, the indicator, `net_control`
//! and mask calls get lv1's wrong state r3.
//!
//! CellGov models a network device with no link. No answer raises a
//! device interrupt, sends an event on the port or writes the indicator.
//!
//! Facts: `docs/reference/facts/lv1/network.md`, sections
//! `The state word` and `The teardown and the reopen`.

mod control;
mod disconnect_port;
mod indicator;
mod interrupt_mask;
mod interrupt_port;
mod registration;
mod state_word;
mod storage_port;

pub(crate) use registration::GROUP;
pub use registration::{NetworkChange, NetworkState};

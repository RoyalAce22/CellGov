//! This group handles these hypercalls:
//! - the network device hypercalls for device 0 of bus 1;
//! - the hypercalls for the wireless adapter's commands;
//! - the connect and the disconnect of the ports that the device bus state
//!   holds for storage.
//!
//! The device bus group carries network state changes through
//! [`NetworkChange::SetUp`] and [`NetworkChange::TornDown`]. The model's
//! network device has no link and produces no device interrupts or events.
//! It does not write the interrupt status indicator.
//!
//! Facts: `topic:lv1.network.state_word`, `topic:lv1.network.teardown_and_the_reopen`.

mod address_list;
mod control;
mod disconnect_port;
mod dma;
mod indicator;
mod interrupt_mask;
mod interrupt_port;
mod multicast;
mod registration;
mod rx_dma;
mod state_word;
mod storage_port;
mod tx_dma;
mod wake_on_lan;
mod wlan;

pub use address_list::AddressListChange;
pub(crate) use registration::GROUP;
pub use registration::{NetworkChange, NetworkState};
pub use wake_on_lan::WakeAddresses;

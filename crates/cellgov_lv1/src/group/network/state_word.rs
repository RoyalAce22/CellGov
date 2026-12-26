//! This module supplies the network device's state word to the indicator, control, mask, DMA and multicast handlers. lv1 checks the word after the bus and device checks and before it checks the remaining inputs.
//!
//! Facts: `topic:lv1.network.state_word`, `topic:lv1.network.teardown_and_the_reopen`.

use super::indicator::NETWORK_DEVICE;
use super::NetworkState;
use crate::group::device_bus::DeviceBusState;

/// The state word that the network handlers use, or a marker for an unknown word.
///
/// Facts: `topic:lv1.network.teardown_and_the_reopen`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StateWord {
    /// The word is 2: the partition holds the device open, and the open's
    /// setup stored 2 [OFW-4.93 lv1 a:0x23E1C8-0x23E1D4].
    Set,
    /// The word is 3: the close's teardown stored it
    /// [OFW-4.93 lv1 a:0x23E0F8-0x23E108], and no open came after it.
    TornDown,
    /// The partition never opened the device. lv1's init sets the word,
    /// and no source gives it.
    Unread,
}

/// The network device's state word for the open set of `devices` and the
/// teardown that `network` holds.
pub(super) fn state_word(devices: &DeviceBusState, network: &NetworkState) -> StateWord {
    if devices.is_open(NETWORK_DEVICE) {
        StateWord::Set
    } else if network.torn_down() {
        StateWord::TornDown
    } else {
        StateWord::Unread
    }
}

#[cfg(test)]
#[path = "tests/state_word_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/after_close_tests.rs"]
mod after_close_tests;

#[cfg(test)]
#[path = "tests/console_state_word_tests.rs"]
mod console_state_word_tests;

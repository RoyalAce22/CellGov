//! This module answers `net_control` request 5, wake on LAN, and holds the two address lists that it changes.
//!
//! lv1 also writes the Ethernet controller's wake registers
//! [OFW-4.93 lv1 a:0x24459C-0x2445B0] [OFW-4.93 lv1 a:0x2446AC-0x2446C4].
//! No modelled call reads them, so the model drops those writes.
//!
//! Facts: `topic:lv1.network.request_5_wake_on_lan`.

use cellgov_ps3_abi::lv1::network::{
    wake_address_is_legal, wake_selector, WakeList, WakeSelector, MULTICAST_WAKE_ADDRESSES,
    NET_CONTROL_ILLEGAL_INPUT_R3, NET_CONTROL_NO_PRIVILEGE_R3, NET_CONTROL_UNSUPPORTED_R3,
    UNICAST_WAKE_ADDRESSES, WAKE_ADDRESS_ABSENT_R3, WAKE_ADDRESS_HELD_R3, WAKE_LIST_FULL_R3,
    WAKE_PACKET_NONE_R3, WAKE_SELECTORS_WITHOUT_PRIVILEGE,
};

use super::address_list::{AddressList, AddressListChange};
use super::registration::WAKE_ADDRESSES_SOURCE;
use super::{NetworkChange, NetworkState};
use crate::identity::ConsoleIdentity;

/// The two address lists of wake on LAN. A close of the network device
/// keeps them. lv1's init stores both lists empty
/// [OFW-4.93 lv1 a:0x3AC6B8-0x3AC6E4].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WakeAddresses {
    unicast: AddressList<UNICAST_WAKE_ADDRESSES>,
    multicast: AddressList<MULTICAST_WAKE_ADDRESSES>,
}

impl WakeAddresses {
    /// The slots of `list`, in lv1's order. A slot of 0 is free.
    pub fn slots(&self, list: WakeList) -> &[u64] {
        match list {
            WakeList::Unicast => self.unicast.slots(),
            WakeList::Multicast => self.multicast.slots(),
        }
    }

    /// Whether `list` matches every address of its kind.
    pub fn matches_all(&self, list: WakeList) -> bool {
        match list {
            WakeList::Unicast => self.unicast.matches_all(),
            WakeList::Multicast => self.multicast.matches_all(),
        }
    }

    /// Applies `change` to `list`.
    pub(super) fn apply(&mut self, list: WakeList, change: AddressListChange) {
        match list {
            WakeList::Unicast => self.unicast.apply(change),
            WakeList::Multicast => self.multicast.apply(change),
        }
    }

    /// The sync-state terms of both lists. An empty list adds no term.
    pub(super) fn sync_term(&self) -> u128 {
        let multicast_base = AddressList::<UNICAST_WAKE_ADDRESSES>::SYNC_OBJECTS;
        self.unicast
            .sync_term(WAKE_ADDRESSES_SOURCE, 0)
            .wrapping_add(
                self.multicast
                    .sync_term(WAKE_ADDRESSES_SOURCE, multicast_base),
            )
    }
}

/// The r3 and the state change of request 5 for the selector `selector`
/// with r7 `address` and r8 `mode`.
///
/// `privileged` tells whether the caller's partition has the privilege.
/// The model's console is one that no network packet turned on.
///
/// Facts: `topic:lv1.network.request_5_wake_on_lan`.
pub(super) fn wake_on_lan(
    selector: u64,
    address: u64,
    mode: u64,
    privileged: bool,
    network: &NetworkState,
    identity: &ConsoleIdentity,
) -> (u64, Option<NetworkChange>) {
    let needs_no_privilege =
        selector < 8 && (WAKE_SELECTORS_WITHOUT_PRIVILEGE >> selector) & 1 != 0;
    if !privileged && !needs_no_privilege {
        return (NET_CONTROL_NO_PRIVILEGE_R3, None);
    }
    let r3 = match wake_selector(selector) {
        None => NET_CONTROL_ILLEGAL_INPUT_R3,
        Some(WakeSelector::MagicPacket) => switch_r3(mode, identity.mac_address != 0),
        Some(WakeSelector::IpAddress) => switch_r3(mode, network.ip_address() != 0),
        Some(WakeSelector::ListedAddress) => switch_r3(mode, true),
        Some(WakeSelector::WakePacket) => WAKE_PACKET_NONE_R3,
        Some(WakeSelector::Add(list)) => {
            return list_answer(list, add(network.wake_addresses(), list, address, mode));
        }
        Some(WakeSelector::Remove(list)) => {
            return list_answer(list, remove(network.wake_addresses(), list, address, mode));
        }
    };
    (r3, None)
}

/// The r3 of a selector that turns one kind of wake off or on. `ready`
/// tells whether lv1 has the address that the wake needs.
fn switch_r3(mode: u64, ready: bool) -> u64 {
    match mode {
        0 => 0,
        1 if ready => 0,
        1 => NET_CONTROL_UNSUPPORTED_R3,
        _ => NET_CONTROL_ILLEGAL_INPUT_R3,
    }
}

/// The answer for `outcome`, a change to `list` or the r3 of a failure.
fn list_answer(
    list: WakeList,
    outcome: Result<Option<AddressListChange>, u64>,
) -> (u64, Option<NetworkChange>) {
    match outcome {
        Ok(change) => (
            0,
            change.map(|change| NetworkChange::WakeListChanged(list, change)),
        ),
        Err(r3) => (r3, None),
    }
}

/// Adds `address` to `list` for the mode 0, and makes the list match every
/// address for the mode 1.
///
/// A list that matches every address takes any legal address with no
/// change.
fn add(
    addresses: &WakeAddresses,
    list: WakeList,
    address: u64,
    mode: u64,
) -> Result<Option<AddressListChange>, u64> {
    match mode {
        0 => {}
        1 => return Ok(Some(AddressListChange::Emptied { matches_all: true })),
        _ => return Err(NET_CONTROL_ILLEGAL_INPUT_R3),
    }
    if !wake_address_is_legal(list, address) {
        return Err(NET_CONTROL_ILLEGAL_INPUT_R3);
    }
    if addresses.matches_all(list) {
        return Ok(None);
    }
    let slots = addresses.slots(list);
    if slots.contains(&address) {
        return Err(WAKE_ADDRESS_HELD_R3);
    }
    slots
        .iter()
        .position(|&held| held == 0)
        .map(|slot| Some(AddressListChange::SlotSet { slot, address }))
        .ok_or(WAKE_LIST_FULL_R3)
}

/// Removes `address` from `list` for the mode 0, and empties the list for
/// the mode 1.
fn remove(
    addresses: &WakeAddresses,
    list: WakeList,
    address: u64,
    mode: u64,
) -> Result<Option<AddressListChange>, u64> {
    match mode {
        0 => {}
        1 => return Ok(Some(AddressListChange::Emptied { matches_all: false })),
        _ => return Err(NET_CONTROL_ILLEGAL_INPUT_R3),
    }
    // lv1 tests the mark before the address
    // [OFW-4.93 lv1 a:0x244948-0x244960] [OFW-4.93 lv1 a:0x2449C0-0x2449D0].
    if addresses.matches_all(list) {
        return Err(WAKE_ADDRESS_ABSENT_R3);
    }
    if !wake_address_is_legal(list, address) {
        return Err(NET_CONTROL_ILLEGAL_INPUT_R3);
    }
    addresses
        .slots(list)
        .iter()
        .position(|&held| held == address)
        .map(|slot| Some(AddressListChange::SlotSet { slot, address: 0 }))
        .ok_or(WAKE_ADDRESS_ABSENT_R3)
}

#[cfg(test)]
#[path = "tests/wake_on_lan_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/wake_slot_range_tests.rs"]
mod slot_range_tests;

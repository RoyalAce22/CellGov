//! Hypercalls 185 and 186, `net_add_multicast_address` and
//! `net_remove_multicast_address`: lv1 keeps a list of the multicast
//! addresses whose frames the network device receives.
//!
//! The handlers answer the calls for the network device; see
//! [`cellgov_ps3_abi::lv1::network`]. lv1 also sets the address filters of
//! the Ethernet controller from the list. The model's device has no link
//! and receives no frame, so the model keeps the list alone.

use cellgov_ps3_abi::lv1::call::{NET_ADD_MULTICAST_ADDRESS, NET_REMOVE_MULTICAST_ADDRESS};
use cellgov_ps3_abi::lv1::network::{
    is_group_address, network_multicast_handlers, NETWORK_BROADCAST_ADDRESS,
    NETWORK_MULTICAST_ABSENT_R3, NETWORK_MULTICAST_ADDRESSES, NETWORK_MULTICAST_ADDRESS_R3,
    NETWORK_MULTICAST_FULL_R3, NETWORK_MULTICAST_HELD_R3, NETWORK_MULTICAST_R6_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::address_list::{AddressList, AddressListChange};
use super::dma::{failed_device_check, lv1_answer};
use super::{NetworkChange, NetworkState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The multicast addresses that the network device receives.
pub(super) type MulticastList = AddressList<NETWORK_MULTICAST_ADDRESSES>;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[
    Hypercall {
        number: NET_ADD_MULTICAST_ADDRESS,
        name: "net_add_multicast_address",
        cost: None,
        handler: |request, input| {
            add_multicast_address(
                request,
                input.firmware,
                input.groups.device_bus(),
                input.groups.network(),
            )
        },
    },
    Hypercall {
        number: NET_REMOVE_MULTICAST_ADDRESS,
        name: "net_remove_multicast_address",
        cost: None,
        handler: |request, input| {
            remove_multicast_address(
                request,
                input.firmware,
                input.groups.device_bus(),
                input.groups.network(),
            )
        },
    },
];

/// An add at a firmware whose handler no lv1 image read shows.
pub(super) const ADD_UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a net_add_multicast_address at a firmware whose lv1 handler is not read");

/// An add before the partition ever opened the network device.
pub(super) const ADD_DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_add_multicast_address before the partition opened the network device, whose state \
     word lv1's init sets",
);

/// A removal at a firmware whose handler no lv1 image read shows.
pub(super) const REMOVE_UNREAD_FIRMWARE: UnmodelledError = UnmodelledError::new(
    "a net_remove_multicast_address at a firmware whose lv1 handler is not read",
);

/// A removal before the partition ever opened the network device.
pub(super) const REMOVE_DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_remove_multicast_address before the partition opened the network device, whose state \
     word lv1's init sets",
);

/// Hypercall 185 adds multicast addresses to the list of device r4 on bus r3.
///
/// An r6 of 0 adds the address r5. An r6 of 1 makes the list match every multicast address, and
/// the handler then ignores r5. A torn-down network device gets
/// [`NETWORK_DMA_WRONG_STATE_R3`](cellgov_ps3_abi::lv1::network::NETWORK_DMA_WRONG_STATE_R3).
///
/// The model refuses these calls:
/// - a call at an unknown firmware;
/// - a call for a device that the partition has never opened.
///
/// Facts: `hcall:net_add_multicast_address`, `topic:lv1.network.multicast_add_function`,
/// `topic:lv1.network.state_word`, `topic:lv1.network.teardown_and_the_reopen`,
/// `topic:lv1.network.4_93_kernel_s_calls_of_net_add_multicast_address`.
pub(crate) fn add_multicast_address(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
    network: &NetworkState,
) -> HypercallDisposition {
    if firmware.and_then(network_multicast_handlers).is_none() {
        return ADD_UNREAD_FIRMWARE.refusal(request);
    }
    if let Some(failure) = failed_device_check(request, devices, network, ADD_DEVICE_NOT_OPEN) {
        return failure;
    }
    let outcome = match request.r(6) {
        0 => add(network.multicast_list(), request.r(5)),
        1 => Ok(Some(AddressListChange::Emptied { matches_all: true })),
        _ => Err(NETWORK_MULTICAST_R6_R3),
    };
    list_answer(outcome)
}

/// Hypercall 186 removes multicast addresses from the list of device r4 on bus r3.
///
/// An r6 of 0 removes the address r5. An r6 of 1 empties the list, and the handler then ignores
/// r5. A torn-down network device gets
/// [`NETWORK_DMA_WRONG_STATE_R3`](cellgov_ps3_abi::lv1::network::NETWORK_DMA_WRONG_STATE_R3).
///
/// The model refuses these calls:
/// - a call at an unknown firmware;
/// - a call for a device that the partition has never opened.
///
/// Facts: `hcall:net_remove_multicast_address`, `topic:lv1.network.multicast_remove_function`,
/// `topic:lv1.network.state_word`, `topic:lv1.network.teardown_and_the_reopen`,
/// `topic:lv1.network.4_93_kernel_s_call_of_net_remove_multicast_address`.
pub(crate) fn remove_multicast_address(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
    network: &NetworkState,
) -> HypercallDisposition {
    if firmware.and_then(network_multicast_handlers).is_none() {
        return REMOVE_UNREAD_FIRMWARE.refusal(request);
    }
    if let Some(failure) = failed_device_check(request, devices, network, REMOVE_DEVICE_NOT_OPEN) {
        return failure;
    }
    let outcome = match request.r(6) {
        0 => remove(network.multicast_list(), request.r(5)),
        1 => Ok(Some(AddressListChange::Emptied { matches_all: false })),
        _ => Err(NETWORK_MULTICAST_R6_R3),
    };
    list_answer(outcome)
}

/// The answer for `outcome`: a success with the change to the list, or the
/// r3 of a failure.
fn list_answer(outcome: Result<Option<AddressListChange>, u64>) -> HypercallDisposition {
    match outcome {
        Ok(change) => {
            let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
            if let Some(change) = change {
                answer.push_change(NetworkChange::MulticastListChanged(change));
            }
            HypercallDisposition::Answered(answer)
        }
        Err(r3) => lv1_answer(r3),
    }
}

/// The change that adds `address` to `list`, or the r3 of a failure.
///
/// These addresses get success with no change:
/// - each group address, while the list matches every address;
/// - the broadcast address.
fn add(list: &MulticastList, address: u64) -> Result<Option<AddressListChange>, u64> {
    if !is_group_address(address) {
        return Err(NETWORK_MULTICAST_ADDRESS_R3);
    }
    if list.matches_all() || address == NETWORK_BROADCAST_ADDRESS {
        return Ok(None);
    }
    let slots = list.slots();
    if slots.contains(&address) {
        return Err(NETWORK_MULTICAST_HELD_R3);
    }
    slots
        .iter()
        .position(|&held| held == 0)
        .map(|slot| Some(AddressListChange::SlotSet { slot, address }))
        .ok_or(NETWORK_MULTICAST_FULL_R3)
}

/// The change that removes `address` from `list`, or the r3 of a failure.
///
/// While the list matches every address, no address can be removed, and
/// lv1 does not check it.
fn remove(list: &MulticastList, address: u64) -> Result<Option<AddressListChange>, u64> {
    if list.matches_all() {
        return Err(NETWORK_MULTICAST_ABSENT_R3);
    }
    if !is_group_address(address) || address == NETWORK_BROADCAST_ADDRESS {
        return Err(NETWORK_MULTICAST_ADDRESS_R3);
    }
    list.slots()
        .iter()
        .position(|&held| held == address)
        .map(|slot| Some(AddressListChange::SlotSet { slot, address: 0 }))
        .ok_or(NETWORK_MULTICAST_ABSENT_R3)
}

#[cfg(test)]
#[path = "tests/multicast_tests.rs"]
mod tests;

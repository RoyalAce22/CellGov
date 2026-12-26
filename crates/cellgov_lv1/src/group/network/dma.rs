//! The checks that the receive DMA and the transmit DMA handlers of the
//! network device share. The multicast handler shares the bus, device and
//! state word checks.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::network::{
    descriptor_device_owned, network_dma_device_r3, NETWORK_DESCRIPTOR_SIZE,
    NETWORK_DESCRIPTOR_STATUS_OFFSET, NETWORK_DMA_WRONG_STATE_R3,
};

use super::indicator::NETWORK_DEVICE;
use super::state_word::{state_word, StateWord};
use super::NetworkState;
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::request::HypercallRequest;

/// A start at a descriptor that is not at a multiple of its size.
pub(super) const UNALIGNED_DESCRIPTOR: UnmodelledError = UnmodelledError::new(
    "a network DMA start at a descriptor whose bus address is not a multiple of 32, whose effect \
     on the network device no source gives",
);

/// A start at a descriptor outside the device's DMA mappings.
pub(super) const UNMAPPED_DESCRIPTOR: UnmodelledError = UnmodelledError::new(
    "a network DMA start at a descriptor whose bus address no DMA mapping of the network device \
     holds, whose effect on the device no source gives",
);

/// A start at a descriptor that the device does not own.
pub(super) const UNOWNED_DESCRIPTOR: UnmodelledError = UnmodelledError::new(
    "a network DMA start at a descriptor whose status word does not give it to the network \
     device, whose effect on the device no source gives",
);

/// lv1's own r3 with r4 to r10 cleared.
pub(super) fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// The disposition of a call that fails the bus, device or state word
/// check, or `None` when the call passes all three. A device that the
/// partition never opened gets the refusal `not_open`.
pub(super) fn failed_device_check(
    request: &HypercallRequest,
    devices: &DeviceBusState,
    network: &NetworkState,
    not_open: UnmodelledError,
) -> Option<HypercallDisposition> {
    if let Some(r3) = network_dma_device_r3(request.r(3), request.r(4)) {
        return Some(lv1_answer(r3));
    }
    match state_word(devices, network) {
        StateWord::Set => None,
        StateWord::TornDown => Some(lv1_answer(NETWORK_DMA_WRONG_STATE_R3)),
        StateWord::Unread => Some(not_open.refusal(request)),
    }
}

/// The refusal of a start that gives the device the descriptor at bus
/// address `descriptor`, or `None` when the device can use the descriptor.
///
/// lv1 checks nothing about a descriptor. No source gives what the device
/// does with one of these:
/// - a descriptor that is not aligned;
/// - a descriptor that no DMA mapping of the device holds;
/// - a descriptor whose status word in `storage` does not give it to the
///   device.
pub(super) fn unusable_descriptor(
    request: &HypercallRequest,
    devices: &DeviceBusState,
    storage: &GuestMemory,
    descriptor: u32,
) -> Option<HypercallDisposition> {
    let refusal = if !descriptor.is_multiple_of(NETWORK_DESCRIPTOR_SIZE) {
        UNALIGNED_DESCRIPTOR
    } else if !descriptor_mapped(devices, descriptor) {
        UNMAPPED_DESCRIPTOR
    } else if !device_owns(storage, descriptor) {
        UNOWNED_DESCRIPTOR
    } else {
        return None;
    };
    Some(refusal.refusal(request))
}

/// Whether one DMA mapping of the network device holds the whole
/// descriptor at bus address `descriptor`.
fn descriptor_mapped(devices: &DeviceBusState, descriptor: u32) -> bool {
    let start = u64::from(descriptor);
    let end = start + u64::from(NETWORK_DESCRIPTOR_SIZE);
    devices.mappings_of(NETWORK_DEVICE).any(|mapping| {
        mapping.bus_address <= start
            && mapping
                .bus_address
                .checked_add(mapping.length)
                .is_some_and(|mapping_end| end <= mapping_end)
    })
}

/// Whether the status word of the descriptor at bus address `descriptor`
/// gives the descriptor to the network device. A word that no DMA window
/// of `storage` reaches does not.
fn device_owns(storage: &GuestMemory, descriptor: u32) -> bool {
    let status = u64::from(descriptor) + u64::from(NETWORK_DESCRIPTOR_STATUS_OFFSET);
    storage
        .dma_view()
        .read_be_u32(NETWORK_DEVICE.bus, NETWORK_DEVICE.device, status)
        .is_some_and(descriptor_device_owned)
}

#[cfg(test)]
#[path = "tests/dma_tests.rs"]
mod tests;

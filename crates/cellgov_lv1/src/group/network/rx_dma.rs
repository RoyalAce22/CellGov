//! Hypercalls 189 and 190, `net_start_rx_dma` and `net_stop_rx_dma`: lv1
//! starts and stops the network device's receive DMA.
//!
//! The handlers answer the calls for the network device; see
//! [`cellgov_ps3_abi::lv1::network`]. The device has no link, so the
//! receive DMA gets no frame, writes no descriptor and raises no
//! interrupt.
//!
//! lv1 writes no descriptor at a stop, and the model writes none. Linux
//! `drivers/net/ethernet/toshiba/ps3_gelic_net.h` gives receive
//! descriptors a forced-end status. No source gives whether the device
//! stores that status at a stop.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::{NET_START_RX_DMA, NET_STOP_RX_DMA};
use cellgov_ps3_abi::lv1::network::{
    descriptor_device_owned, rx_dma_device_r3, rx_dma_handlers, NETWORK_DESCRIPTOR_SIZE,
    NETWORK_DESCRIPTOR_STATUS_OFFSET, RX_DMA_START_BUSY_R3, RX_DMA_START_R6_R3,
    RX_DMA_WRONG_STATE_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::indicator::NETWORK_DEVICE;
use super::state_word::{state_word, StateWord};
use super::{NetworkChange, NetworkState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[
    Hypercall {
        number: NET_START_RX_DMA,
        name: "net_start_rx_dma",
        cost: None,
        handler: |request, input| {
            start_rx_dma(
                request,
                input.firmware,
                input.groups.device_bus(),
                input.groups.network(),
                input.storage,
            )
        },
    },
    Hypercall {
        number: NET_STOP_RX_DMA,
        name: "net_stop_rx_dma",
        cost: None,
        handler: |request, input| {
            stop_rx_dma(
                request,
                input.firmware,
                input.groups.device_bus(),
                input.groups.network(),
            )
        },
    },
];

/// A start at a firmware whose handler no lv1 image read shows.
const START_UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a net_start_rx_dma at a firmware whose lv1 handler is not read");

/// A stop at a firmware whose handler no lv1 image read shows.
const STOP_UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a net_stop_rx_dma at a firmware whose lv1 handler is not read");

/// A start before the partition ever opened the network device.
const START_DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_start_rx_dma before the partition opened the network device, whose state word lv1's \
     init sets",
);

/// A stop before the partition ever opened the network device.
const STOP_DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_stop_rx_dma before the partition opened the network device, whose state word lv1's \
     init sets",
);

/// The call for a descriptor that is not at a multiple of its size.
const UNALIGNED_DESCRIPTOR: UnmodelledError = UnmodelledError::new(
    "a net_start_rx_dma for a descriptor whose bus address is not a multiple of 32, whose effect \
     on the network device no source gives",
);

/// The call for a descriptor outside the device's DMA mappings.
const UNMAPPED_DESCRIPTOR: UnmodelledError = UnmodelledError::new(
    "a net_start_rx_dma for a descriptor whose bus address no DMA mapping of the network device \
     holds, whose effect on the device no source gives",
);

/// The call for a descriptor that the device does not own.
const UNOWNED_DESCRIPTOR: UnmodelledError = UnmodelledError::new(
    "a net_start_rx_dma for a descriptor whose status word does not give it to the network \
     device, whose effect on the device no source gives",
);

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// The disposition of a call that fails the bus, device or state word
/// check, or `None` when the call passes all three. A device that the
/// partition never opened gets the refusal `not_open`.
fn failed_device_check(
    request: &HypercallRequest,
    devices: &DeviceBusState,
    network: &NetworkState,
    not_open: UnmodelledError,
) -> Option<HypercallDisposition> {
    if let Some(r3) = rx_dma_device_r3(request.r(3), request.r(4)) {
        return Some(lv1_answer(r3));
    }
    match state_word(devices, network) {
        StateWord::Set => None,
        StateWord::TornDown => Some(lv1_answer(RX_DMA_WRONG_STATE_R3)),
        StateWord::Unread => Some(not_open.refusal(request)),
    }
}

/// Hypercall 189 starts the receive DMA of device r4 on bus r3 at the descriptor at bus address r5.
///
/// lv1 gives the device only the low word of r5. A torn-down network device gets
/// [`RX_DMA_WRONG_STATE_R3`]. A start while the receive DMA runs gets
/// [`RX_DMA_START_BUSY_R3`].
///
/// The model refuses these calls:
/// - a call at an unknown firmware;
/// - a call for a device that the partition has never opened;
/// - a start at a descriptor that is not aligned, that no DMA mapping of the device holds, or whose
///   status word in `storage` does not give it to the device. lv1 checks none of the three, and no
///   source gives what the device then does.
///
/// Facts: `hcall:net_start_rx_dma`, `topic:lv1.network.receive_dma_start_function`,
/// `topic:lv1.network.state_word`, `topic:lv1.network.teardown_and_the_reopen`,
/// `topic:lv1.network.4_93_kernel_s_call_of_net_start_rx_dma`.
pub(crate) fn start_rx_dma(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
    network: &NetworkState,
    storage: &GuestMemory,
) -> HypercallDisposition {
    if firmware.and_then(rx_dma_handlers).is_none() {
        return START_UNREAD_FIRMWARE.refusal(request);
    }
    if let Some(failure) = failed_device_check(request, devices, network, START_DEVICE_NOT_OPEN) {
        return failure;
    }
    if request.r(6) != 0 {
        return lv1_answer(RX_DMA_START_R6_R3);
    }
    if network.rx_dma().is_some() {
        return lv1_answer(RX_DMA_START_BUSY_R3);
    }
    let descriptor = request.r(5) as u32;
    if !descriptor.is_multiple_of(NETWORK_DESCRIPTOR_SIZE) {
        return UNALIGNED_DESCRIPTOR.refusal(request);
    }
    if !descriptor_mapped(devices, descriptor) {
        return UNMAPPED_DESCRIPTOR.refusal(request);
    }
    if !device_owns(storage, descriptor) {
        return UNOWNED_DESCRIPTOR.refusal(request);
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(NetworkChange::RxDmaStarted(descriptor));
    HypercallDisposition::Answered(answer)
}

/// Hypercall 190 stops the receive DMA of device r4 on bus r3.
///
/// A stop gets 0, whether or not the receive DMA runs. A torn-down network device gets
/// [`RX_DMA_WRONG_STATE_R3`]. The model refuses these calls:
/// - a call at an unknown firmware;
/// - a call for a device that the partition has never opened.
///
/// Facts: `hcall:net_stop_rx_dma`, `topic:lv1.network.receive_dma_stop_function`,
/// `topic:lv1.network.state_word`, `topic:lv1.network.teardown_and_the_reopen`,
/// `topic:lv1.network.4_93_kernel_s_call_of_net_stop_rx_dma`.
pub(crate) fn stop_rx_dma(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
    network: &NetworkState,
) -> HypercallDisposition {
    if firmware.and_then(rx_dma_handlers).is_none() {
        return STOP_UNREAD_FIRMWARE.refusal(request);
    }
    if let Some(failure) = failed_device_check(request, devices, network, STOP_DEVICE_NOT_OPEN) {
        return failure;
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(NetworkChange::RxDmaStopped);
    HypercallDisposition::Answered(answer)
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
#[path = "tests/rx_dma_tests.rs"]
mod tests;

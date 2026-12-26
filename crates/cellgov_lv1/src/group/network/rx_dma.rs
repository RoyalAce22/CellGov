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
    network_dma_handlers, NETWORK_DMA_START_BUSY_R3, NETWORK_DMA_START_R6_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::dma::{failed_device_check, lv1_answer, unusable_descriptor};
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
pub(super) const START_UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a net_start_rx_dma at a firmware whose lv1 handler is not read");

/// A stop at a firmware whose handler no lv1 image read shows.
pub(super) const STOP_UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a net_stop_rx_dma at a firmware whose lv1 handler is not read");

/// A start before the partition ever opened the network device.
pub(super) const START_DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_start_rx_dma before the partition opened the network device, whose state word lv1's \
     init sets",
);

/// A stop before the partition ever opened the network device.
pub(super) const STOP_DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_stop_rx_dma before the partition opened the network device, whose state word lv1's \
     init sets",
);

/// Hypercall 189 starts the receive DMA of device r4 on bus r3 at the descriptor at bus address r5.
///
/// lv1 gives the device only the low word of r5. A torn-down network device gets
/// [`NETWORK_DMA_WRONG_STATE_R3`](cellgov_ps3_abi::lv1::network::NETWORK_DMA_WRONG_STATE_R3).
/// A start while the receive DMA runs gets [`NETWORK_DMA_START_BUSY_R3`].
///
/// The model refuses these calls:
/// - a call at an unknown firmware;
/// - a call for a device that the partition has never opened;
/// - a start at a descriptor that [`unusable_descriptor`] refuses.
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
    if firmware.and_then(network_dma_handlers).is_none() {
        return START_UNREAD_FIRMWARE.refusal(request);
    }
    if let Some(failure) = failed_device_check(request, devices, network, START_DEVICE_NOT_OPEN) {
        return failure;
    }
    if request.r(6) != 0 {
        return lv1_answer(NETWORK_DMA_START_R6_R3);
    }
    if network.rx_dma().is_some() {
        return lv1_answer(NETWORK_DMA_START_BUSY_R3);
    }
    let descriptor = request.r(5) as u32;
    if let Some(refusal) = unusable_descriptor(request, devices, storage, descriptor) {
        return refusal;
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(NetworkChange::RxDmaStarted(descriptor));
    HypercallDisposition::Answered(answer)
}

/// Hypercall 190 stops the receive DMA of device r4 on bus r3.
///
/// A stop gets 0, whether or not the receive DMA runs. A torn-down network device gets
/// [`NETWORK_DMA_WRONG_STATE_R3`](cellgov_ps3_abi::lv1::network::NETWORK_DMA_WRONG_STATE_R3).
///
/// The model refuses these calls:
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
    if firmware.and_then(network_dma_handlers).is_none() {
        return STOP_UNREAD_FIRMWARE.refusal(request);
    }
    if let Some(failure) = failed_device_check(request, devices, network, STOP_DEVICE_NOT_OPEN) {
        return failure;
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(NetworkChange::RxDmaStopped);
    HypercallDisposition::Answered(answer)
}

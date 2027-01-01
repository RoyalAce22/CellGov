//! Hypercalls 187 and 188, `net_start_tx_dma` and `net_stop_tx_dma`: lv1
//! starts and stops the network device's transmit DMA, and queues one
//! start while that DMA runs.
//!
//! The model does not finish a transmit: a started transmit DMA sends no
//! frame, writes no descriptor, raises no interrupt and runs until lv1
//! stops it. lv1 takes a queued start only from the device's interrupt, so
//! a queued start stays queued.
//!
//! Most likely the console's device finishes a transmit without an Ethernet
//! link, because Linux puts the wireless frames in the same chain of
//! descriptors. No source states it.
//!
//! The model's DMA always stops, so no stop gets lv1's -24 for a
//! controller that does not become idle. At a stop, lv1 clears only the
//! enable bit of the DMA and asks for no force end, so the model writes no
//! descriptor.
//!
//! Facts: `topic:lv1.network.dma_control_register`,
//! `lv1.network.net_start_tx_dma.linux_one_chain`,
//! `lv1.network.net_stop_tx_dma.linux_pending_descriptor`.

use cellgov_diag::Gap;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::{NET_START_TX_DMA, NET_STOP_TX_DMA};
use cellgov_ps3_abi::lv1::network::{
    network_dma_handlers, NETWORK_DMA_START_BUSY_R3, NETWORK_DMA_START_R6_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::dma::{failed_device_check, lv1_answer, unusable_descriptor};
use super::{NetworkChange, NetworkState};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[
    Hypercall {
        number: NET_START_TX_DMA,
        name: "net_start_tx_dma",
        cost: None,
        handler: |request, input| {
            start_tx_dma(
                request,
                input.firmware,
                input.groups.device_bus(),
                input.groups.network(),
                input.storage,
            )
        },
    },
    Hypercall {
        number: NET_STOP_TX_DMA,
        name: "net_stop_tx_dma",
        cost: None,
        handler: |request, input| {
            stop_tx_dma(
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
    UnmodelledError::new("a net_start_tx_dma at a firmware whose lv1 handler is not read");

/// A stop at a firmware whose handler no lv1 image read shows.
pub(super) const STOP_UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a net_stop_tx_dma at a firmware whose lv1 handler is not read");

/// A start before the partition ever opened the network device.
pub(super) const START_DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_start_tx_dma before the partition opened the network device, whose state word lv1's \
     init sets",
);

/// A stop before the partition ever opened the network device.
pub(super) const STOP_DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_stop_tx_dma before the partition opened the network device, whose state word lv1's \
     init sets",
);

/// The part that a started or a queued transmit lacks.
const TRANSMIT: Gap = unmodelled("the transmit of a network frame");

/// Hypercall 187 starts the transmit DMA of device r4 on bus r3 at the descriptor at bus address
/// r5.
///
/// lv1 gives the device only the low word of r5. A call for a torn-down network device gets
/// [`NETWORK_DMA_WRONG_STATE_R3`](cellgov_ps3_abi::lv1::network::NETWORK_DMA_WRONG_STATE_R3).
/// An r6 other than 0 gets [`NETWORK_DMA_START_R6_R3`].
///
/// While the transmit DMA runs, lv1 does not check the descriptor, and the model refuses none:
/// - a start with no start queued gets 0, and lv1 queues all 64 bits of r5. An r5 of 0 leaves the
///   queue empty;
/// - a start with a start queued gets [`NETWORK_DMA_START_BUSY_R3`].
///
/// The model refuses these calls:
/// - a call at an unknown firmware;
/// - a call for a device that the partition has never opened;
/// - a start of an idle transmit DMA at a descriptor that [`unusable_descriptor`] refuses.
///
/// Facts: `hcall:net_start_tx_dma`, `topic:lv1.network.transmit_dma_start_function`,
/// `topic:lv1.network.state_word`, `topic:lv1.network.teardown_and_the_reopen`,
/// `topic:lv1.network.4_93_kernel_s_call_of_net_start_tx_dma`.
pub(crate) fn start_tx_dma(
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
    let r5 = request.r(5);
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    if network.tx_dma().is_some() {
        if network.queued_tx_dma().is_some() {
            return lv1_answer(NETWORK_DMA_START_BUSY_R3);
        }
        if r5 != 0 {
            answer.push_change(NetworkChange::TxDmaQueued(r5));
            answer = answer.assuming(TRANSMIT);
        }
        return HypercallDisposition::Answered(answer);
    }
    let descriptor = r5 as u32;
    if let Some(refusal) = unusable_descriptor(request, devices, storage, descriptor) {
        return refusal;
    }
    answer.push_change(NetworkChange::TxDmaStarted(descriptor));
    HypercallDisposition::Answered(answer.assuming(TRANSMIT))
}

/// Hypercall 188 stops the transmit DMA of device r4 on bus r3.
///
/// A stop gets 0, whether or not the transmit DMA runs. A stop of a running DMA keeps a queued
/// start, and a stop with no running DMA drops it. A call for a torn-down network device gets
/// [`NETWORK_DMA_WRONG_STATE_R3`](cellgov_ps3_abi::lv1::network::NETWORK_DMA_WRONG_STATE_R3).
/// The model refuses these calls:
/// - a call at an unknown firmware;
/// - a call for a device that the partition has never opened.
///
/// Facts: `hcall:net_stop_tx_dma`, `topic:lv1.network.transmit_dma_stop_function`,
/// `topic:lv1.network.state_word`, `topic:lv1.network.teardown_and_the_reopen`,
/// `topic:lv1.network.4_93_kernel_s_call_of_net_stop_tx_dma`.
pub(crate) fn stop_tx_dma(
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
    answer.push_change(NetworkChange::TxDmaStopped);
    HypercallDisposition::Answered(answer)
}

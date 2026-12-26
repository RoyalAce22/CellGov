//! Hypercall 191, `net_set_interrupt_status_indicator`: lv1 keeps the
//! address where it reports the network device's interrupt status.
//!
//! The handler answers the call for the indicator addresses in the
//! partition's real mode region and in the regions that `allocate_memory`
//! created; see [`cellgov_ps3_abi::lv1::network`].

use cellgov_ps3_abi::lv1::call::NET_SET_INTERRUPT_STATUS_INDICATOR;
use cellgov_ps3_abi::lv1::interrupt::region_lookup_base;
use cellgov_ps3_abi::lv1::network::{
    status_indicator_device_r3, status_indicator_handler, STATUS_INDICATOR_ADDRESS_R3,
    STATUS_INDICATOR_ALIGN, STATUS_INDICATOR_BUS, STATUS_INDICATOR_DEVICE, STATUS_INDICATOR_R6_R3,
    STATUS_INDICATOR_SET_R3, STATUS_INDICATOR_WRONG_STATE_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::state_word::{state_word, StateWord};
use super::{NetworkChange, NetworkState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::{DeviceBusState, OpenDevice};
use crate::group::hypercall::Hypercall;
use crate::group::memory::region::{real_mode_size, MemoryState};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: NET_SET_INTERRUPT_STATUS_INDICATOR,
    name: "net_set_interrupt_status_indicator",
    cost: None,
    handler: |request, input| {
        set_status_indicator(
            request,
            input.firmware,
            input.groups.device_bus(),
            input.groups.memory().regions(),
            input.groups.network(),
        )
    },
}];

/// The network device: device 0 of bus 1.
pub(super) const NETWORK_DEVICE: OpenDevice = OpenDevice {
    bus: STATUS_INDICATOR_BUS,
    device: STATUS_INDICATOR_DEVICE,
};

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError = UnmodelledError::new(
    "a net_set_interrupt_status_indicator at a firmware whose lv1 handler is not read",
);

/// The call before the partition ever opened the network device.
const DEVICE_NOT_OPEN: UnmodelledError = UnmodelledError::new(
    "a net_set_interrupt_status_indicator before the partition opened the network device, whose \
     state word lv1's init sets",
);

/// The call at a firmware whose real mode size no source gives.
const NO_REAL_MODE_SIZE: UnmodelledError = UnmodelledError::new(
    "a net_set_interrupt_status_indicator at a firmware whose real mode size no source gives",
);

/// The call for an indicator in neither the real mode region nor an
/// `allocate_memory` region.
const REGION_NOT_HELD: UnmodelledError = UnmodelledError::new(
    "a network interrupt status indicator in neither the partition's real mode region nor a \
     region that allocate_memory created",
);

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// The size of the `allocate_memory` region at `base`, or `None` when
/// `memory` holds no such region. Each such region passes lv1's class and
/// page object checks.
///
/// Facts: `topic:lv1.network.indicator_address`, `topic:lv1.uart.allocated_region`.
fn allocated_region_size(memory: &MemoryState, base: u64) -> Option<u64> {
    memory
        .regions()
        .iter()
        .find(|region| region.lpar_address == base)
        .map(|region| region.size)
}

/// Hypercall 191 registers r5 as the interrupt status indicator for device r4 on bus r3.
///
/// lv1 accepts an r5 in the real mode region or in an `allocate_memory` region. An r5 at or past
/// the end of its region gets [`STATUS_INDICATOR_ADDRESS_R3`]. A torn-down network device gets
/// [`STATUS_INDICATOR_WRONG_STATE_R3`].
///
/// The model treats the real mode region as one that passes lv1's class and page object checks.
///
/// The model refuses the call in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the partition has never opened the device;
/// - r5 lies in neither kind of region;
/// - no source gives the real mode size for `firmware`, and r5 is a real mode address.
///
/// Facts: `hcall:net_set_interrupt_status_indicator`, `topic:lv1.network.state_word`,
/// `topic:lv1.network.teardown_and_the_reopen`, `topic:lv1.network.indicator_address`,
/// `topic:lv1.network.registration`,
/// `topic:lv1.network.4_93_kernel_s_call_of_net_set_interrupt_status_indicator`.
pub(crate) fn set_status_indicator(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
    memory: &MemoryState,
    network: &NetworkState,
) -> HypercallDisposition {
    set_status_indicator_with(request, firmware, devices, memory, network, real_mode_size)
}

/// The answer of [`set_status_indicator`], with `real_mode_size` as the source of the real mode
/// size.
fn set_status_indicator_with(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
    memory: &MemoryState,
    network: &NetworkState,
    real_mode_size: fn(&str) -> Option<u64>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| status_indicator_handler(fw).is_some()) else {
        return UNREAD_FIRMWARE.refusal(request);
    };
    if let Some(r3) = status_indicator_device_r3(request.r(3), request.r(4)) {
        return lv1_answer(r3);
    }
    match state_word(devices, network) {
        StateWord::Set => {}
        StateWord::TornDown => return lv1_answer(STATUS_INDICATOR_WRONG_STATE_R3),
        StateWord::Unread => return DEVICE_NOT_OPEN.refusal(request),
    }
    if request.r(6) != 0 {
        return lv1_answer(STATUS_INDICATOR_R6_R3);
    }
    let address = request.r(5);
    if !address.is_multiple_of(STATUS_INDICATOR_ALIGN) {
        return lv1_answer(STATUS_INDICATOR_ADDRESS_R3);
    }
    let base = region_lookup_base(address);
    let region_size = if base == 0 {
        real_mode_size(firmware).ok_or(NO_REAL_MODE_SIZE)
    } else {
        allocated_region_size(memory, base).ok_or(REGION_NOT_HELD)
    };
    let region_size = match region_size {
        Ok(size) => size,
        Err(missing) => return missing.refusal(request),
    };
    // lv1 finds no region for an address at or past the region's end
    // [OFW-4.93 lv1 a:0x2CE798-0x2CE7A8].
    if address - base >= region_size {
        return lv1_answer(STATUS_INDICATOR_ADDRESS_R3);
    }
    if network.status_indicator().is_some() {
        return lv1_answer(STATUS_INDICATOR_SET_R3);
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(NetworkChange::StatusIndicatorSet(address));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/status_indicator_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/status_indicator_real_mode_size_tests.rs"]
mod real_mode_size_tests;

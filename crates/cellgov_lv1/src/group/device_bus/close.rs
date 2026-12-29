//! Handles hypercall 171 (`close_device`) for devices on a partition's open buses.
//! See [`close_device`] for the handler's model limits and [`cellgov_ps3_abi::lv1::device_bus`] for its device checks.

use cellgov_mem::{DmaWindowChange, GuestMemory};
use cellgov_ps3_abi::lv1::call::CLOSE_DEVICE;
use cellgov_ps3_abi::lv1::device_bus::{
    close_device_check_r3, close_device_handler, open_device_path_read, opens_storage_bus,
    CLOSE_DEVICE_NOT_OPEN_R3,
};
use cellgov_ps3_abi::lv1::network::{STATUS_INDICATOR_BUS, STATUS_INDICATOR_DEVICE};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::mmio_unmap::maps_mmio;
use super::{DeviceBusChange, DeviceBusState, OpenDevice};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::memory::address_space::AddressSpaceState;
use crate::group::network::NetworkChange;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: CLOSE_DEVICE,
    name: "close_device",
    cost: None,
    handler: |request, input| {
        close_device(
            request,
            input.firmware,
            input.groups.device_bus(),
            input.groups.memory().spaces(),
            input.storage,
        )
    },
}];

/// The network device: device 0 of bus 1.
pub(super) const NETWORK_DEVICE: OpenDevice = OpenDevice {
    bus: STATUS_INDICATOR_BUS,
    device: STATUS_INDICATOR_DEVICE,
};

/// The close of a device that lv1 finds through state that CellGov does
/// not model.
///
/// The close of a storage device cancels the partition's requests in the table
/// of that device. The table of the disk also holds the requests of the flash
/// device, so an answer to a close of the disk must cancel each request of
/// [`StorageState::disk_requests`](crate::StorageState::disk_requests).
///
/// Facts: `topic:lv1.storage.request_cancel`.
const OTHER_DEVICE: UnmodelledError = UnmodelledError::new(
    "a close of a device of buses 1 to 3 other than devices 0, 1 and 2 of bus 1, or of devices 0 \
     to 6 of bus 4, which lv1 finds through state that CellGov does not model",
);

/// The close of the storage bus that the partition holds open.
const STORAGE_BUS: UnmodelledError = UnmodelledError::new(
    "a close of the storage bus that the partition holds open, whose lv1 path reads the state of \
     the storage devices and their requests",
);

/// The close of a device with an MMIO mapping whose region a page table
/// entry maps.
const MAPPED_PAGE: UnmodelledError = UnmodelledError::new(
    "a close_device while a page table entry maps a page of the MMIO of a mapping of the device, \
     whose release calls methods of the region's users that are not read",
);

/// The close at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a close_device at a firmware whose lv1 handler is not read");

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 171 closes device r4 of bus r3 for the calling partition.
///
/// The close removes the device's DMA and MMIO mappings and frees its DMA regions. It also removes the corresponding DMA windows. A close of the network device carries [`NetworkChange::TornDown`].
/// The model assumes that each hardware wait in the network teardown finishes.
/// It also assumes that the MMIO waits finish when no page table entry maps the MMIO.
///
/// The call is a refusal if:
/// - no image read shows the handler for `firmware`;
/// - the call closes the storage bus while the partition holds it open;
/// - the call targets a device that lv1 finds through unmodelled state:
///   - devices 0 through 6 on bus 4;
///   - devices on buses 1 through 3 other than bus 1 devices 0 through 2;
/// - a valid page table entry in `storage` maps the device's MMIO (see [`maps_mmio`]);
/// - a device owns a byte of a page table, and the device to close has an MMIO mapping whose
///   real address a source gives.
///
/// Facts: `hcall:close_device`, `topic:lv1.device_bus.close_function`,
/// `topic:lv1.device_bus.close_of_bus_1_device_0`,
/// `topic:lv1.device_bus.teardown_steps_of_the_network_device`,
/// `topic:lv1.device_bus.close_entry_of_bus_1_device_0`,
/// `topic:lv1.device_bus.close_of_bus_1_devices_1_and_2`,
/// `topic:lv1.device_bus.close_of_the_storage_bus`.
pub(crate) fn close_device(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &DeviceBusState,
    spaces: &AddressSpaceState,
    storage: &GuestMemory,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| close_device_handler(fw).is_some()) else {
        return UNREAD_FIRMWARE.refusal(request);
    };
    let (bus, device) = (request.r(3), request.r(4));
    if let Some(r3) = close_device_check_r3(bus, device) {
        return lv1_answer(r3);
    }
    if opens_storage_bus(bus, device) {
        if state.storage_bus_open().is_none() {
            return lv1_answer(CLOSE_DEVICE_NOT_OPEN_R3);
        }
        return STORAGE_BUS.refusal(request);
    }
    let device = OpenDevice { bus, device };
    if !open_device_path_read(device.bus, device.device) {
        return OTHER_DEVICE.refusal(request);
    }
    if !state.is_open(device) {
        return lv1_answer(CLOSE_DEVICE_NOT_OPEN_R3);
    }
    let mappings = state
        .mmio_mappings()
        .filter(|mapping| mapping.bus == device.bus && mapping.device == device.device);
    for mapping in mappings {
        match maps_mmio(firmware, &mapping, spaces, storage) {
            Ok(false) => {}
            Ok(true) => return MAPPED_PAGE.refusal(request),
            Err(unread) => {
                return unread.refusal(
                    request,
                    "a close_device call's page table search",
                    "a close_device call with no storage for a page table",
                )
            }
        }
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(DeviceBusChange::Closed(device));
    if state.mappings_of(device).next().is_some() {
        answer.dma_windows.push(DmaWindowChange::Close {
            bus: device.bus,
            device: device.device,
        });
    }
    if device == NETWORK_DEVICE {
        answer.push_change(NetworkChange::TornDown);
    }
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/close_device_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/close_device_state_tests.rs"]
mod state_tests;

#[cfg(test)]
#[path = "tests/console_close_device_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/close_device_mmio_tests.rs"]
mod mmio_tests;

#[cfg(test)]
#[path = "tests/mmio_owned_table_tests.rs"]
mod mmio_owned_table_tests;

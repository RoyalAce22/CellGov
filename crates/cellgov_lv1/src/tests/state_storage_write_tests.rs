//! A storage write whose sectors the disk takes, and whose event the model
//! does not cover.

use super::*;
use crate::{
    DeviceBusChange, EventReceivePort, IrqStateBitmapKey, SectorBytes, StateChange, StorageChange,
    StorageCompletion, StorageDevicePort, StorageRequest, StorageRequestKind,
};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::STORAGE_WRITE;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::storage_device_read::FLASH_DEVICE_ID;

const PORT: u64 = 40;
const DUE: GuestTicks = GuestTicks::new(1_000);

#[test]
fn a_write_whose_event_is_a_refusal_changes_no_sector_and_waits() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.set_sector_source(FLASH_DEVICE_ID, 2, Arc::new(SectorBytes(vec![0x5A; 512])));
    let write = StorageRequest {
        kind: StorageRequestKind::Write,
        device: FLASH_DEVICE_ID,
        tag: 0,
        region: 2,
        start: 0,
        count: 1,
        flags: 0xC,
        buffer: 0x1000,
        due: DUE,
        completion: None,
        caller: UnitId::new(1),
        pc: 0x100,
    };
    // Thread 1 registered no bitmap, so the model does not cover the event.
    let connected = EventReceivePort {
        id: PORT,
        connection: Some(IrqStateBitmapKey {
            ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
            thread: 1,
        }),
        plug: 9,
    };
    let changes: [StateChange; 3] = [
        InterruptChange::PortConstructed(connected).into(),
        DeviceBusChange::StorageDevicePortConnected(StorageDevicePort {
            device: FLASH_DEVICE_ID,
            port: PORT,
        })
        .into(),
        StorageChange::DeviceRequested(write).into(),
    ];
    for change in changes {
        hv.apply_change_unchecked(change);
    }
    let before = hv.groups().clone();
    let event = StorageCompletion {
        unit: UnitId::new(1),
        tick: DUE,
    };
    let (msrs, running) = (SavedMsrs::default(), RunningThreads::default());
    let answer = hv.complete_storage_request(&event, &GuestMemory::new(0x2000), &msrs, &running);
    // The text is that of the event, so the disk already took the sectors.
    let refusal = HypercallRefusal::UnmodelledInput {
        number: STORAGE_WRITE,
        unit: UnitId::new(1),
        pc: 0x100,
        what: unmodelled(
            "an event on a plug of a thread that registered no interrupt state bitmap",
        ),
    };
    assert_eq!(answer, Err(refusal));
    assert_eq!(hv.refusal(), Some(refusal));
    assert_eq!(hv.missing_sectors(), None);
    assert_eq!(hv.groups(), &before);
}

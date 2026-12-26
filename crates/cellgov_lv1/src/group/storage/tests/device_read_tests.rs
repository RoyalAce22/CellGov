use super::*;
use crate::group::device_bus::{DeviceBusChange, DmaMapping, StorageDeviceOpen, StorageDevicePort};
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::InterruptChange;
use crate::group::memory::region::MemoryRegion;
use crate::Hypervisor;
use cellgov_ps3_abi::lv1::call::STORAGE_GET_ASYNC_STATUS;
use cellgov_ps3_abi::lv1::storage_status::{
    ASYNC_STATUS_NONE_STATUS, ASYNC_STATUS_NOT_READY_STATUS, ASYNC_STATUS_NO_DEVICE_STATUS,
};

/// The `sc` of the kernel's storage read
/// [OFW-4.93 lv2_kernel a:0x80000000000AACC4].
const KERNEL_READ_SC: u64 = 0x8000_0000_000A_ACC4;

/// The r5 of the kernel's open of a storage device
/// [OFW-4.93 lv2_kernel a:0x80000000000AC0FC-0x80000000000AC120].
const KERNEL_OPEN_R5: u64 = 0x8000_0000_0000_0000;

const BUFFER_ADDRESS: u64 = 0x1_0000;
const MAPPED_BYTES: u64 = 0x1000;
const REGION_ADDRESS: u64 = 0x0000_6400_0200_0000;
const REGION_BYTES: u64 = 0x10_0000;
const TICK: u64 = 5_000;
const PORT: u64 = 40;

/// One sector from the start of region 2 of the flash device, as the
/// kernel's volume probe reads it
/// [OFW-4.93 lv2_kernel a:0x80000000001DC9D0-0x80000000001DC9DC]. The flags
/// are those of CellGov's run of the 4.93 kernel.
const KERNEL_READ: [u64; 6] = [FLASH_DEVICE_ID, 2, 0, 1, 4, BUFFER_ADDRESS];

fn call(number: u64, tick: u64, args: &[u64]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..args.len()].copy_from_slice(args);
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs,
        pc: KERNEL_READ_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(tick),
        time_base: 0,
    }
}

fn memory() -> GuestMemory {
    GuestMemory::new(0x2_0000)
}

/// A 4.93 hypervisor whose partition opened each device from 0 to 4,
/// allocated a region, mapped a buffer for the flash device, and connected a
/// port to the flash device.
fn opened() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let port = InterruptChange::PortConstructed(EventReceivePort::new(PORT));
    hv.apply_change_unchecked(port.into());
    let opens = (0..5).map(|device| {
        DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
            device,
            r5: KERNEL_OPEN_R5,
        })
    });
    let mapped = DeviceBusChange::DmaRegionMapped(DmaMapping {
        bus: STORAGE_BUS_ID,
        device: FLASH_DEVICE_ID,
        bus_address: 0xC000_0000,
        lpar_address: BUFFER_ADDRESS,
        length: MAPPED_BYTES,
    });
    let connected = DeviceBusChange::StorageDevicePortConnected(StorageDevicePort {
        device: FLASH_DEVICE_ID,
        port: PORT,
    });
    for change in opens.chain([mapped, connected]) {
        hv.apply_change_unchecked(change.into());
    }
    let region = MemoryRegion {
        lpar_address: REGION_ADDRESS,
        size: REGION_BYTES,
        page_size_exp: 20,
        unit_id: 1,
        counter: 3,
    };
    hv.apply_change_unchecked(region.into());
    hv
}

fn read_at(hv: &mut Hypervisor, tick: u64, args: &[u64]) -> HypercallDisposition {
    hv.dispatch_with(&call(STORAGE_READ, tick, args), &memory())
}

/// r3, r4 and r5 of the answer.
fn registers(disposition: HypercallDisposition) -> [u64; 3] {
    match disposition {
        HypercallDisposition::Answered(answer) => {
            let outputs = answer.outputs().expect("the table return");
            assert_eq!(outputs[2..], [0; 5]);
            [answer.r3, outputs[0], outputs[1]]
        }
        refused => panic!("{refused:?}"),
    }
}

fn status_of(hv: &mut Hypervisor, device: u64) -> [u64; 3] {
    registers(hv.dispatch(&call(STORAGE_GET_ASYNC_STATUS, TICK, &[device])))
}

fn complete(
    hv: &mut Hypervisor,
    tick: u64,
    sectors: Option<&[u8]>,
) -> Result<Option<DeviceInterruptAnswer>, HypercallRefusal> {
    let event = StorageCompletion {
        unit: UnitId::new(9),
        tick: GuestTicks::new(tick),
        sectors,
    };
    let (msrs, running) = (SavedMsrs::default(), RunningThreads::default());
    hv.complete_storage_request(&event, &memory(), &msrs, &running)
}

fn refusal(what: UnmodelledError) -> HypercallRefusal {
    HypercallRefusal::UnmodelledInput {
        number: STORAGE_READ,
        unit: UnitId::new(1),
        pc: KERNEL_READ_SC,
        what: what.what,
    }
}

#[test]
fn a_call_that_fails_a_check_gets_lv1s_status_and_makes_no_request() {
    const NO_ENTRY: u64 = 0xFFFF_FFFA;
    const WRONG_STATE: u64 = 0xFFFF_FFF5;
    const BAD_PARAMETER: u64 = 0xFFFF_FFEF;
    // Each row: the arguments, r3 and r4.
    let rows = [
        ([5, 2, 0, 1, 0, BUFFER_ADDRESS], NO_ENTRY, 0),
        ([4, 7, 0, 1, 0, BUFFER_ADDRESS], NO_ENTRY, 0),
        ([4, 2, 0x6_3E00, 1, 0, BUFFER_ADDRESS], BAD_PARAMETER, 0),
        // The disk refuses a null buffer after the request took its tag, so
        // r4 keeps the tag. A tag of the flash device keeps its mark.
        ([3, 2, 0, 1, 0, 0], BAD_PARAMETER, 0),
        ([4, 2, 0, 1, 0, 0], BAD_PARAMETER, 1 << 63),
        ([4, 2, 0, 0, 0, 0], BAD_PARAMETER, 1 << 63),
    ];
    for (args, r3, r4) in rows {
        let mut hv = opened();
        let before = hv.groups().clone();
        let answer = registers(read_at(&mut hv, TICK, &args));
        assert_eq!(answer, [r3, r4, 0], "{args:x?}");
        assert_eq!(hv.groups(), &before, "{args:x?}");
    }
    let mut closed = Hypervisor::new();
    closed.set_firmware("4.93");
    let answer = registers(read_at(&mut closed, TICK, &KERNEL_READ));
    assert_eq!(answer, [WRONG_STATE, 0, 0]);
}

#[test]
fn a_read_that_the_model_does_not_cover_is_a_refusal_by_name() {
    let rows = [
        ([1, 2, 0, 1, 0, BUFFER_ADDRESS], DEVICE_METHOD),
        ([4, 2, 0, 1, 1 << 32, BUFFER_ADDRESS], ALL_REGIONS),
        ([4, 0, 0, 1, 0, BUFFER_ADDRESS], NO_READ_RIGHT),
        ([4, 2, 0, 1, 2, BUFFER_ADDRESS], FLAGS),
        ([4, 2, 0, 1, 0x20, BUFFER_ADDRESS], FLAGS),
        ([4, 2, 0, 1, 0, 0x4000_0000], BUFFER),
        (
            [4, 2, 0, 1, 0, REGION_ADDRESS + REGION_BYTES - 8],
            BUFFER_PAST_REGION,
        ),
        ([4, 2, 0, 9, 0, BUFFER_ADDRESS], UNMAPPED_BUFFER),
        ([4, 2, 0, 1, 0, BUFFER_ADDRESS - 1], UNMAPPED_BUFFER),
    ];
    for (args, what) in rows {
        let mut hv = opened();
        assert_eq!(
            read_at(&mut hv, TICK, &args),
            HypercallDisposition::Refused(refusal(what)),
            "{args:x?}"
        );
    }
}

#[test]
fn the_disk_serves_the_requests_of_both_devices_one_after_the_other() {
    let mut hv = opened();
    let time = REQUEST_TIME.raw();
    // Each row: the device, the tick of the call and the time of its
    // completion. The 8 sectors fill the mapping of the flash device, which
    // serves the disk too.
    let rows = [
        (FLASH_DEVICE_ID, TICK, TICK + time),
        (DISK_DEVICE_ID, TICK + 1, TICK + 2 * time),
        (FLASH_DEVICE_ID, TICK + 9 * time, TICK + 10 * time),
    ];
    for (tag, (device, tick, due)) in (0u8..).zip(rows) {
        let args = [device, 2, 3, 8, 0, BUFFER_ADDRESS];
        assert_eq!(
            registers(read_at(&mut hv, tick, &args)),
            [0, u64::from(tag), 0]
        );
        let held = hv.groups().storage().disk_requests().last();
        let expected = StorageRequest {
            device,
            tag,
            region: 2,
            start: 3,
            count: 8,
            flags: 0,
            buffer: BUFFER_ADDRESS,
            due: GuestTicks::new(due),
            completion: None,
            caller: UnitId::new(1),
            pc: KERNEL_READ_SC,
        };
        assert_eq!(held, Some(expected));
    }
}

#[test]
fn the_seventeenth_request_gets_busy_until_the_partition_takes_a_completed_one() {
    let mut hv = opened();
    for tag in 0..16 {
        assert_eq!(registers(read_at(&mut hv, TICK, &KERNEL_READ)), [0, tag, 0]);
    }
    let busy = [0xFFFF_FFF7, 0, 0];
    // lv1 tests the tags before it checks the buffer.
    for (count, buffer) in [(1, BUFFER_ADDRESS), (1, 0), (0, 0), (1, 0x4000_0000)] {
        let args = [FLASH_DEVICE_ID, 2, 0, count, 0, buffer];
        let answer = registers(read_at(&mut hv, TICK, &args));
        assert_eq!(answer, busy, "{args:x?}");
    }
    let due = TICK + REQUEST_TIME.raw();
    assert!(matches!(
        complete(&mut hv, due, Some(&[0; 512])),
        Ok(Some(_))
    ));
    assert_eq!(registers(read_at(&mut hv, due, &KERNEL_READ)), busy);
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [0, 0, 0]);
    assert_eq!(registers(read_at(&mut hv, due, &KERNEL_READ)), [0, 0, 0]);
}

#[test]
fn the_disk_completes_in_call_order_and_the_status_gives_the_lowest_tag() {
    let mut hv = opened();
    let time = REQUEST_TIME.raw();
    for tag in 0..3 {
        assert_eq!(registers(read_at(&mut hv, TICK, &KERNEL_READ)), [0, tag, 0]);
    }
    let sectors = Some(&[0u8; 512][..]);
    let first = complete(&mut hv, TICK + time, sectors);
    assert!(matches!(first, Ok(Some(_))));
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [0, 0, 0]);
    // The next request takes the freed tag 0, behind the tags 1 and 2.
    let again = read_at(&mut hv, TICK + time, &KERNEL_READ);
    assert_eq!(registers(again), [0, 0, 0]);
    for (place, tags) in [(2, vec![1u8]), (3, vec![1, 2]), (4, vec![0, 1, 2])] {
        let answer = complete(&mut hv, TICK + place * time, sectors);
        assert!(matches!(answer, Ok(Some(_))), "{place}");
        let completed: Vec<u8> = hv
            .groups()
            .storage()
            .disk_requests()
            .filter(|read| read.completion.is_some())
            .map(|read| read.tag)
            .collect();
        assert_eq!(completed, tags, "{place}");
    }
    for tag in 0..3 {
        assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [0, tag, 0]);
    }
}

#[test]
fn a_completion_writes_the_sectors_then_gives_the_status_and_the_devices_event() {
    let mut hv = opened();
    registers(read_at(&mut hv, TICK, &KERNEL_READ));
    let due = TICK + REQUEST_TIME.raw();
    let none = zero_extended(ASYNC_STATUS_NONE_STATUS);
    assert_eq!(complete(&mut hv, due - 1, Some(&[0; 512])), Ok(None));
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [none, 0, 0]);
    let sectors: Vec<u8> = (0..512).map(|at| (at % 251) as u8).collect();
    let answer = complete(&mut hv, due, Some(&sectors))
        .expect("a covered completion")
        .expect("a due request");
    let written = Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(BUFFER_ADDRESS), 512).expect("the buffer"),
        bytes: WritePayload::new(sectors),
        source: UnitId::new(9),
        source_time: GuestTicks::new(due),
    };
    assert_eq!(answer.effects, [written]);
    assert!(hv.event_receive_ports().is_pending(PORT));
    // The disk holds the request, and only the flash device gives it.
    assert_eq!(status_of(&mut hv, DISK_DEVICE_ID), [none, 0, 0]);
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [0, 0, 0]);
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [none, 0, 0]);
    assert_eq!(hv.groups().storage().disk_requests().count(), 0);
}

#[test]
fn a_read_of_no_sectors_completes_in_the_call() {
    // Each row: the device, and whether the partition connected a port to it.
    for (device, connected) in [(DISK_DEVICE_ID, false), (FLASH_DEVICE_ID, true)] {
        let mut hv = opened();
        let args = [device, 2, 0, 0, 0, 0x4000_0000];
        assert_eq!(registers(read_at(&mut hv, TICK, &args)), [0, 0, 0]);
        assert_eq!(hv.event_receive_ports().is_pending(PORT), connected);
        assert_eq!(hv.groups().storage().next_disk_request(), None);
        assert_eq!(status_of(&mut hv, device), [0, 0, 0]);
    }
}

#[test]
fn a_completion_without_the_requests_sectors_is_a_refusal_and_the_request_waits() {
    let due = TICK + REQUEST_TIME.raw();
    let rows = [(None, NO_SECTORS), (Some(&[0u8; 511][..]), SECTORS_LENGTH)];
    for (sectors, what) in rows {
        let mut hv = opened();
        registers(read_at(&mut hv, TICK, &KERNEL_READ));
        let before = hv.groups().clone();
        assert_eq!(complete(&mut hv, due, sectors), Err(refusal(what)));
        assert_eq!(hv.refusal(), Some(refusal(what)));
        assert_eq!(hv.groups(), &before);
    }
}

#[test]
fn a_status_call_for_an_absent_or_closed_device_gets_lv1s_status() {
    let absent = zero_extended(ASYNC_STATUS_NO_DEVICE_STATUS);
    let closed = zero_extended(ASYNC_STATUS_NOT_READY_STATUS);
    assert_eq!(status_of(&mut opened(), 5), [absent, 0, 0]);
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [closed, 0, 0]);
}

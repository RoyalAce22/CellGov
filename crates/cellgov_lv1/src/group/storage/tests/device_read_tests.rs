use super::super::device_write::WRITE;
use super::*;
use crate::group::device_bus::{DeviceBusChange, DmaMapping, StorageDeviceOpen, StorageDevicePort};
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::InterruptChange;
use crate::group::memory::region::MemoryRegion;
use crate::{Hypervisor, IrqStateBitmapKey, SectorBytes, SectorSource, SectorSourceError};
use cellgov_ps3_abi::lv1::call::STORAGE_GET_ASYNC_STATUS;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::storage_registration::STORAGE_BUS_ID;
use cellgov_ps3_abi::lv1::storage_status::{
    ASYNC_STATUS_NONE_STATUS, ASYNC_STATUS_NOT_READY_STATUS, ASYNC_STATUS_NO_DEVICE_STATUS,
};
use std::sync::Arc;

#[path = "device_read_register_tests.rs"]
mod register_owned;

#[path = "device_read_buffer_tests.rs"]
mod buffer;

#[path = "device_mapping_tests.rs"]
mod mapping;

#[path = "device_read_flush_tests.rs"]
mod flush;

#[path = "disk_tests.rs"]
mod ata_command;

#[path = "device_write_tests.rs"]
mod write;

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

/// A 4.93 hypervisor whose partition opened each device from 0 to 4 and
/// allocated a region. The partition also mapped a buffer for the flash
/// device and connected a port to it. A source gives region 2 of the flash
/// device.
fn opened() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.set_sector_source(FLASH_DEVICE_ID, 2, Arc::new(SectorBytes(region_bytes())));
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

/// The bytes of the 8 sectors that the source of region 2 of the flash
/// device holds.
fn region_bytes() -> Vec<u8> {
    (0..8 * 512).map(|at| (at % 251) as u8).collect()
}

fn complete(
    hv: &mut Hypervisor,
    tick: u64,
) -> Result<Option<DeviceInterruptAnswer>, HypercallRefusal> {
    complete_in(hv, tick, &memory())
}

/// Both parts of a completion, with the disk's write as the first effect.
fn complete_in(
    hv: &mut Hypervisor,
    tick: u64,
    memory: &GuestMemory,
) -> Result<Option<DeviceInterruptAnswer>, HypercallRefusal> {
    let event = StorageCompletion {
        unit: UnitId::new(9),
        tick: GuestTicks::new(tick),
    };
    let (msrs, running) = (SavedMsrs::default(), RunningThreads::default());
    let sectors = hv.due_sector_write(&event, memory)?;
    let answer = hv.complete_storage_request(&event, memory, &msrs, &running)?;
    let Some(sectors) = sectors else {
        assert_eq!(answer, None);
        return Ok(None);
    };
    let mut answer = answer.expect("the same request is due");
    answer.effects.insert(0, sectors);
    Ok(Some(answer))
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
    const DENIED: u64 = 0xFFFF_FFFC;
    const NO_ENTRY: u64 = 0xFFFF_FFFA;
    const WRONG_STATE: u64 = 0xFFFF_FFF5;
    const BAD_PARAMETER: u64 = 0xFFFF_FFEF;
    // Each row: the arguments, the call, r3 and r4.
    let rows = [
        // The disk refuses a null buffer after the request took its tag, so
        // r4 keeps the tag. The r4 of a flash request also has bit 63 set.
        ([3, 2, 0, 1, 0, 0], STORAGE_READ, BAD_PARAMETER, 0),
        ([3, 2, 0, 1, 0xC, 0], STORAGE_WRITE, BAD_PARAMETER, 0),
        ([4, 1, 0, 1, 0xC, BUFFER_ADDRESS], STORAGE_WRITE, DENIED, 0),
        ([4, 2, 0, 0, 0, 0], STORAGE_READ, BAD_PARAMETER, 1 << 63),
        ([4, 2, 0, 1, 0, 0], STORAGE_READ, BAD_PARAMETER, 1 << 63),
        ([4, 2, 0, 1, 0xC, 0], STORAGE_WRITE, BAD_PARAMETER, 1 << 63),
        (
            [4, 2, 0, 1, 0xD, BUFFER_ADDRESS],
            STORAGE_WRITE,
            BAD_PARAMETER,
            0,
        ),
        (
            [4, 2, 0x6_3E00, 1, 0, BUFFER_ADDRESS],
            STORAGE_READ,
            BAD_PARAMETER,
            0,
        ),
        (
            [4, 2, 0x6_3E00, 1, 0xC, BUFFER_ADDRESS],
            STORAGE_WRITE,
            BAD_PARAMETER,
            0,
        ),
        ([4, 6, 0, 1, 4, BUFFER_ADDRESS], STORAGE_READ, DENIED, 0),
        ([4, 6, 0, 1, 0xC, BUFFER_ADDRESS], STORAGE_WRITE, DENIED, 0),
        ([4, 7, 0, 1, 0, BUFFER_ADDRESS], STORAGE_READ, NO_ENTRY, 0),
        (
            [4, 7, 0, 1, 0xC, BUFFER_ADDRESS],
            STORAGE_WRITE,
            NO_ENTRY,
            0,
        ),
        ([5, 2, 0, 1, 0, BUFFER_ADDRESS], STORAGE_READ, NO_ENTRY, 0),
        (
            [5, 2, 0, 1, 0xC, BUFFER_ADDRESS],
            STORAGE_WRITE,
            NO_ENTRY,
            0,
        ),
    ];
    for (args, number, r3, r4) in rows {
        let mut hv = opened();
        let before = hv.groups().clone();
        let request = call(number, TICK, &args);
        let answer = registers(hv.dispatch_with(&request, &memory()));
        assert_eq!(answer, [r3, r4, 0], "{args:x?}: call {number}");
        assert_eq!(hv.groups(), &before, "{args:x?}: call {number}");
    }
    let mut closed = Hypervisor::new();
    closed.set_firmware("4.93");
    let answer = registers(read_at(&mut closed, TICK, &KERNEL_READ));
    assert_eq!(answer, [WRONG_STATE, 0, 0]);
    // With the tags 0 and 1 held, the refused null buffer gives the tag 2.
    for (device, r4) in [(DISK_DEVICE_ID, 2), (FLASH_DEVICE_ID, (1 << 63) | 2)] {
        let mut hv = opened();
        for tag in 0..2 {
            assert_eq!(registers(read_at(&mut hv, TICK, &KERNEL_READ)), [0, tag, 0]);
        }
        let args = [device, 2, 0, 1, 0, 0];
        let answer = registers(read_at(&mut hv, TICK, &args));
        assert_eq!(answer, [BAD_PARAMETER, r4, 0], "{args:x?}");
    }
}

#[test]
fn a_call_that_the_model_does_not_cover_is_a_refusal_by_name() {
    let write = &WRITE.refusals;
    let past_region = REGION_ADDRESS + REGION_BYTES - 8;
    // Each row: the arguments, the call and what the refusal names.
    let rows = [
        ([1, 2, 0, 1, 0, BUFFER_ADDRESS], STORAGE_READ, DEVICE_METHOD),
        ([1, 2, 0, 1, 4, BUFFER_ADDRESS], STORAGE_WRITE, write.device),
        // Bit 1 of a write counts the hidden region of the disk, as bit 32
        // does. So lv1 holds a region 3, and its region 2 is another one.
        (
            [3, 2, 0x3F_FFF8, 1, 2, BUFFER_ADDRESS],
            STORAGE_WRITE,
            write.all_regions,
        ),
        (
            [3, 3, 0, 1, 2, BUFFER_ADDRESS],
            STORAGE_WRITE,
            write.all_regions,
        ),
        (
            [4, 2, 0, 1, 0, BUFFER_ADDRESS - 1],
            STORAGE_READ,
            UNMAPPED_BUFFER,
        ),
        // Inside the real mode region, past the end of the memory.
        ([4, 2, 0, 1, 0, 0x3_0000], STORAGE_READ, BUFFER),
        ([4, 2, 0, 1, 0, 0x4000_0000], STORAGE_READ, BUFFER),
        (
            [4, 2, 0, 1, 0, past_region],
            STORAGE_READ,
            BUFFER_PAST_REGION,
        ),
        ([4, 2, 0, 1, 2, BUFFER_ADDRESS], STORAGE_READ, FLAGS),
        ([4, 2, 0, 1, 4, 0x4000_0000], STORAGE_WRITE, write.buffer),
        (
            [4, 2, 0, 1, 4, past_region],
            STORAGE_WRITE,
            write.buffer_past_region,
        ),
        // Bit 4 of a write changes the write cache, and bit 33 changes the
        // partition of the request.
        (
            [4, 2, 0, 1, 0x10, BUFFER_ADDRESS],
            STORAGE_WRITE,
            write.flags,
        ),
        ([4, 2, 0, 1, 0x20, BUFFER_ADDRESS], STORAGE_READ, FLAGS),
        (
            [4, 2, 0, 1, 1 << 32, BUFFER_ADDRESS],
            STORAGE_READ,
            ALL_REGIONS,
        ),
        (
            [4, 2, 0, 1, 1 << 32, BUFFER_ADDRESS],
            STORAGE_WRITE,
            write.all_regions,
        ),
        (
            [4, 2, 0, 1, 1 << 33, BUFFER_ADDRESS],
            STORAGE_WRITE,
            write.flags,
        ),
        (
            [4, 2, 0, 9, 0, BUFFER_ADDRESS],
            STORAGE_READ,
            UNMAPPED_BUFFER,
        ),
        (
            [4, 2, 0, 9, 4, BUFFER_ADDRESS],
            STORAGE_WRITE,
            write.unmapped_buffer,
        ),
    ];
    for (args, number, what) in rows {
        let mut hv = opened();
        let refused = HypercallRefusal::UnmodelledInput {
            number,
            unit: UnitId::new(1),
            pc: KERNEL_READ_SC,
            what: what.what,
        };
        assert_eq!(
            hv.dispatch_with(&call(number, TICK, &args), &memory()),
            HypercallDisposition::Refused(refused),
            "{args:x?}: call {number}"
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
        // Two requests wait, and this one goes behind the second.
        (FLASH_DEVICE_ID, TICK + 2, TICK + 3 * time),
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
            kind: StorageRequestKind::Read,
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
    assert!(matches!(complete(&mut hv, due), Ok(Some(_))));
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
    assert!(matches!(complete(&mut hv, TICK + time), Ok(Some(_))));
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [0, 0, 0]);
    // The next request takes the freed tag 0, behind the tags 1 and 2.
    let again = read_at(&mut hv, TICK + time, &KERNEL_READ);
    assert_eq!(registers(again), [0, 0, 0]);
    for (place, tags) in [(2, vec![1u8]), (3, vec![1, 2]), (4, vec![0, 1, 2])] {
        let answer = complete(&mut hv, TICK + place * time);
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
    let third_and_fourth = [FLASH_DEVICE_ID, 2, 2, 2, 4, BUFFER_ADDRESS];
    registers(read_at(&mut hv, TICK, &third_and_fourth));
    let due = TICK + REQUEST_TIME.raw();
    let none = zero_extended(ASYNC_STATUS_NONE_STATUS);
    assert_eq!(complete(&mut hv, due - 1), Ok(None));
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [none, 0, 0]);
    // The disk's write alone gives no status and no event.
    let event = StorageCompletion {
        unit: UnitId::new(9),
        tick: GuestTicks::new(due),
    };
    assert!(matches!(
        hv.due_sector_write(&event, &memory()),
        Ok(Some(_))
    ));
    assert!(!hv.event_receive_ports().is_pending(PORT));
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [none, 0, 0]);
    let answer = complete(&mut hv, due)
        .expect("a covered completion")
        .expect("a due request");
    let written = Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(BUFFER_ADDRESS), 1024).expect("the buffer"),
        bytes: WritePayload::new(region_bytes()[1024..2048].to_vec()),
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
fn a_call_of_no_sectors_completes_in_the_call_and_changes_no_sector() {
    // Each row: the device, the call, its flags, and whether the partition
    // connected a port to the device.
    let rows = [
        (DISK_DEVICE_ID, STORAGE_READ, 0, false),
        (FLASH_DEVICE_ID, STORAGE_READ, 0, true),
        (FLASH_DEVICE_ID, STORAGE_WRITE, 0xC, true),
    ];
    for (device, number, flags, connected) in rows {
        let mut hv = opened();
        let args = [device, 2, 0, 0, flags, 0x4000_0000];
        let request = call(number, TICK, &args);
        let answer = registers(hv.dispatch_with(&request, &memory()));
        let row = format!("device {device}: call {number}");
        assert_eq!(answer, [0, 0, 0], "{row}");
        let pending = hv.event_receive_ports().is_pending(PORT);
        assert_eq!(pending, connected, "{row}");
        assert_eq!(hv.groups().storage().next_disk_request(), None, "{row}");
        let written = hv.groups().storage().written_sectors().count();
        assert_eq!(written, 0, "{row}");
        assert_eq!(status_of(&mut hv, device), [0, 0, 0], "{row}");
    }
    // Thread 0 registered no bitmap, so the model does not cover the event.
    let mut hv = opened();
    let connected = InterruptChange::PlugConnect(EventReceivePort {
        id: PORT,
        connection: Some(IrqStateBitmapKey {
            ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
            thread: 0,
        }),
        plug: 9,
    });
    hv.apply_change_unchecked(connected.into());
    let what = "an event on a plug of a thread that registered no interrupt state bitmap";
    let refused = refusal(UnmodelledError::new(what));
    let args = [FLASH_DEVICE_ID, 2, 0, 0, 0, 0x4000_0000];
    assert_eq!(
        read_at(&mut hv, TICK, &args),
        HypercallDisposition::Refused(refused)
    );
}

/// A source that gives no bytes, for the reason that it holds.
#[derive(Debug)]
struct Failing(SectorSourceError);

impl SectorSource for Failing {
    fn identity(&self) -> [u8; 32] {
        [0; 32]
    }

    fn read(&self, _start: u64, _sectors: &mut [u8]) -> Result<(), SectorSourceError> {
        Err(self.0.clone())
    }
}

#[test]
fn a_completion_without_the_requests_sectors_is_a_refusal_and_the_request_waits() {
    let due = TICK + REQUEST_TIME.raw();
    let (device, region) = (FLASH_DEVICE_ID, 2);
    let changed = SectorSourceError::Changed {
        name: "vsh/etc/index.dat".to_string(),
    };
    let unreadable = SectorSourceError::Unreadable {
        name: "vsh/etc/index.dat".to_string(),
        reason: "access denied".to_string(),
    };
    let from_source = |source| MissingSectors::Source {
        device,
        region,
        source,
    };
    let past_end = from_source(SectorSourceError::PastEnd { sector: 8 });
    // Each row: the read, a source that replaces that of the region, why the
    // bytes are missing, and what the refusal names.
    let rows = [
        (
            [DISK_DEVICE_ID, region, 0, 1, 4, BUFFER_ADDRESS],
            None,
            MissingSectors::NoSource {
                device: DISK_DEVICE_ID,
                region,
            },
            "the completion of a storage_read of a storage region that has no sector source",
        ),
        (
            [device, 3, 0, 1, 4, BUFFER_ADDRESS],
            None,
            MissingSectors::NoSource { device, region: 3 },
            "the completion of a storage_read of a storage region that has no sector source",
        ),
        (
            [device, region, 0, 1, 0, BUFFER_ADDRESS],
            None,
            MissingSectors::FlagClear { device, region },
            "the completion of a storage_read with flag bit 2 clear, whose bytes no evidence shows",
        ),
        (
            [DISK_DEVICE_ID, 1, 0, 1, 4, BUFFER_ADDRESS],
            None,
            MissingSectors::FlagSet {
                device: DISK_DEVICE_ID,
                region: 1,
            },
            "the completion of a storage_read with flag bit 2 set, whose bytes no evidence shows",
        ),
        (
            [device, region, 7, 2, 4, BUFFER_ADDRESS],
            None,
            past_end,
            "the completion of a storage_read past the end of its sector source",
        ),
        (
            KERNEL_READ,
            Some(changed.clone()),
            from_source(changed),
            "the completion of a storage_read whose sector source changed during the run",
        ),
        (
            KERNEL_READ,
            Some(unreadable.clone()),
            from_source(unreadable),
            "the completion of a storage_read whose sector source cannot be read",
        ),
    ];
    for (args, failure, missing, what) in rows {
        let mut hv = opened();
        hv.set_sector_source(DISK_DEVICE_ID, 1, Arc::new(SectorBytes(region_bytes())));
        if let Some(failure) = failure {
            hv.set_sector_source(device, region, Arc::new(Failing(failure)));
        }
        let answer = registers(read_at(&mut hv, TICK, &args));
        assert_eq!(answer, [0, 0, 0], "{what}");
        assert_eq!(hv.missing_sectors(), None, "{what}");
        let before = hv.groups().clone();
        let named = refusal(UnmodelledError::new(what));
        assert_eq!(complete(&mut hv, due), Err(named));
        assert_eq!(hv.refusal(), Some(named));
        assert_eq!(hv.missing_sectors(), Some(&missing));
        assert_eq!(hv.groups(), &before, "{what}");
    }
    // A completion keeps an earlier refusal as the first one.
    let mut hv = opened();
    let sourceless = [DISK_DEVICE_ID, region, 0, 1, 4, BUFFER_ADDRESS];
    registers(read_at(&mut hv, TICK, &sourceless));
    let first = HypercallDisposition::Refused(refusal(DEVICE_METHOD));
    assert_eq!(
        read_at(&mut hv, TICK, &[1, 2, 0, 1, 0, BUFFER_ADDRESS]),
        first
    );
    assert!(complete(&mut hv, due).is_err());
    assert_eq!(hv.refusal(), Some(refusal(DEVICE_METHOD)));
    assert_eq!(hv.missing_sectors(), None);
}

#[test]
fn a_status_call_for_an_absent_or_closed_device_gets_lv1s_status() {
    let absent = zero_extended(ASYNC_STATUS_NO_DEVICE_STATUS);
    let closed = zero_extended(ASYNC_STATUS_NOT_READY_STATUS);
    assert_eq!(status_of(&mut opened(), 5), [absent, 0, 0]);
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [closed, 0, 0]);
    // The open check comes before the method check.
    assert_eq!(status_of(&mut hv, 0), [closed, 0, 0]);
}

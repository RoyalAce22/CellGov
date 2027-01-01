//! A write of a storage device, which the disk holds with its reads.

use super::super::super::device_write::WRITE;
use super::*;
use crate::answer::unmodelled;
use crate::group::storage::written_sectors::SectorPlace;
use cellgov_mem::{DmaView, OwnedBytes, RegisterStore, RegisterWord};

/// The `sc` of the kernel's storage write
/// [OFW-4.93 lv2_kernel a:0x80000000000AAC1C].
const KERNEL_WRITE_SC: u64 = 0x8000_0000_000A_AC1C;

/// The first write of the 4.93 kernel to a storage device in CellGov's run.
/// The start sector, the count and the buffer are values of this test.
const KERNEL_WRITE: [u64; 6] = [FLASH_DEVICE_ID, 2, 3, 2, 0xC, BUFFER_ADDRESS];

fn write_at(hv: &mut Hypervisor, tick: u64, args: &[u64]) -> HypercallDisposition {
    let request = HypercallRequest {
        pc: KERNEL_WRITE_SC,
        ..call(STORAGE_WRITE, tick, args)
    };
    hv.dispatch_with(&request, &memory())
}

/// Memory whose mapped buffer holds `byte` in each place.
fn filled(byte: u8) -> GuestMemory {
    let mut memory = memory();
    let buffer = ByteRange::new(GuestAddr::new(BUFFER_ADDRESS), MAPPED_BYTES).expect("the buffer");
    let bytes = vec![byte; MAPPED_BYTES as usize];
    memory.apply_commit(buffer, &bytes).expect("the fill");
    memory
}

/// The completion of the write that is due at `tick`, with the buffer in
/// `memory`.
fn complete_write(
    hv: &mut Hypervisor,
    tick: u64,
    memory: &GuestMemory,
) -> Result<Option<DeviceInterruptAnswer>, HypercallRefusal> {
    let event = StorageCompletion {
        unit: UnitId::new(9),
        tick: GuestTicks::new(tick),
    };
    assert_eq!(hv.due_sector_write(&event, memory), Ok(None));
    let (msrs, running) = (SavedMsrs::default(), RunningThreads::default());
    hv.complete_storage_request(&event, memory, &msrs, &running)
}

fn write_refusal(what: &'static str) -> HypercallRefusal {
    HypercallRefusal::UnmodelledInput {
        number: STORAGE_WRITE,
        unit: UnitId::new(1),
        pc: KERNEL_WRITE_SC,
        what: unmodelled(what),
    }
}

/// The bytes that the completion of a read lands.
fn landed(answer: Result<Option<DeviceInterruptAnswer>, HypercallRefusal>) -> Vec<u8> {
    let answer = answer.expect("a covered completion").expect("a due read");
    match &answer.effects[..] {
        [Effect::SharedWriteIntent { bytes, .. }] => bytes.bytes().to_vec(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_write_changes_its_sectors_at_the_completion_for_the_later_reads() {
    let mut hv = opened();
    let time = REQUEST_TIME.raw();
    let whole_region = [FLASH_DEVICE_ID, 2, 0, 8, 4, BUFFER_ADDRESS];
    // The disk serves the first read before the write, and the second after.
    assert_eq!(registers(read_at(&mut hv, TICK, &whole_region)), [0, 0, 0]);
    assert_eq!(registers(write_at(&mut hv, TICK, &KERNEL_WRITE)), [0, 1, 0]);
    assert_eq!(registers(read_at(&mut hv, TICK, &whole_region)), [0, 2, 0]);
    assert_eq!(landed(complete(&mut hv, TICK + time)), region_bytes());
    // The buffer held zeroes at the call. The disk takes the bytes that it
    // holds at the completion.
    assert!(matches!(
        complete_write(&mut hv, TICK + 2 * time, &filled(0xA5)),
        Ok(Some(_))
    ));
    let held: Vec<_> = hv.groups().storage().written_sectors().collect();
    let place = |sector| SectorPlace {
        device: FLASH_DEVICE_ID,
        region: 2,
        sector,
    };
    let bytes = [0xA5; 512];
    assert_eq!(held, [(place(3), &bytes[..]), (place(4), &bytes[..])]);
    let mut changed = region_bytes();
    changed[3 * 512..5 * 512].fill(0xA5);
    assert_eq!(landed(complete(&mut hv, TICK + 3 * time)), changed);

    let fifth = [FLASH_DEVICE_ID, 2, 4, 1, 4, BUFFER_ADDRESS];
    let tick = TICK + 9 * time;
    registers(write_at(&mut hv, tick, &fifth));
    assert!(matches!(
        complete_write(&mut hv, tick + time, &filled(0x11)),
        Ok(Some(_))
    ));
    registers(read_at(&mut hv, tick + time, &whole_region));
    changed[4 * 512..5 * 512].fill(0x11);
    assert_eq!(landed(complete(&mut hv, tick + 2 * time)), changed);
}

#[test]
fn a_completed_write_gives_the_devices_event_and_its_status_and_no_memory_write() {
    let mut hv = opened();
    registers(write_at(&mut hv, TICK, &KERNEL_WRITE));
    assert!(!hv.event_receive_ports().is_pending(PORT));
    let answer = complete_write(&mut hv, TICK + REQUEST_TIME.raw(), &filled(0xA5))
        .expect("a covered completion")
        .expect("a due request");
    assert_eq!(answer.effects, []);
    assert!(hv.event_receive_ports().is_pending(PORT));
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [0, 0, 0]);
    assert_eq!(hv.groups().storage().disk_requests().count(), 0);
}

#[test]
fn a_failed_source_stops_a_read_whose_sectors_the_partition_wrote() {
    let mut hv = opened();
    let time = REQUEST_TIME.raw();
    registers(write_at(&mut hv, TICK, &KERNEL_WRITE));
    assert!(matches!(
        complete_write(&mut hv, TICK + time, &filled(0xA5)),
        Ok(Some(_))
    ));
    let source = SectorSourceError::Changed {
        name: "vsh/etc/index.dat".to_string(),
    };
    hv.set_sector_source(FLASH_DEVICE_ID, 2, Arc::new(Failing(source.clone())));
    let written = [FLASH_DEVICE_ID, 2, 3, 2, 4, BUFFER_ADDRESS];
    registers(read_at(&mut hv, TICK + time, &written));
    let what = "the completion of a storage_read whose sector source changed during the run";
    let named = refusal(UnmodelledError::new(what));
    assert_eq!(complete(&mut hv, TICK + 2 * time), Err(named));
    let missing = MissingSectors::Source {
        device: FLASH_DEVICE_ID,
        region: 2,
        source,
    };
    assert_eq!(hv.missing_sectors(), Some(&missing));
}

#[test]
fn a_write_holds_flag_bit_3_whether_the_call_sets_it_or_not() {
    let states = [4, 0xC].map(|flags| {
        let mut hv = opened();
        let args = [FLASH_DEVICE_ID, 2, 3, 2, flags, BUFFER_ADDRESS];
        assert_eq!(registers(write_at(&mut hv, TICK, &args)), [0, 0, 0]);
        hv.groups().clone()
    });
    assert_eq!(states[0], states[1]);
    let expected = StorageRequest {
        kind: StorageRequestKind::Write,
        device: FLASH_DEVICE_ID,
        tag: 0,
        region: 2,
        start: 3,
        count: 2,
        flags: 0xC,
        buffer: BUFFER_ADDRESS,
        due: GuestTicks::new(TICK + REQUEST_TIME.raw()),
        completion: None,
        caller: UnitId::new(1),
        pc: KERNEL_WRITE_SC,
    };
    let held: Vec<_> = states[0].storage().disk_requests().collect();
    assert_eq!(held, [expected]);
}

/// Memory whose device owns the last word of the first sector of the buffer.
fn owned_buffer() -> GuestMemory {
    const FILE: u64 = 0x240_0381_0010;
    fn no_store(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
        false
    }
    fn at_word(words: &[RegisterWord]) -> OwnedBytes {
        ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 4)
            .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
    }
    let mut memory = memory();
    let word = u32::try_from(BUFFER_ADDRESS + 0x1FC).expect("a word");
    memory
        .declare_unmodelled(FILE - 0x10, 0x1000)
        .expect("span");
    memory
        .declare_registers(&[(FILE, RegisterWord::known(word))], no_store)
        .expect("registers");
    memory.declare_register_owner(FILE, at_word).expect("owner");
    memory
}

#[test]
fn a_write_whose_sectors_the_disk_cannot_take_is_a_refusal_and_waits() {
    let device = FLASH_DEVICE_ID;
    // Each row: the write, the memory at the completion, why the region has
    // no bytes, and what the refusal names.
    let rows = [
        (
            [device, 3, 0, 1, 0xC, BUFFER_ADDRESS],
            memory(),
            Some(MissingSectors::NoSource { device, region: 3 }),
            "the completion of a storage_write of a storage region that has no sector source",
        ),
        (
            [device, 2, 0, 1, 8, BUFFER_ADDRESS],
            memory(),
            Some(MissingSectors::FlagClear { device, region: 2 }),
            "the bytes of a storage_write with flag bit 2 clear",
        ),
        (
            [DISK_DEVICE_ID, 1, 0, 1, 0xC, BUFFER_ADDRESS],
            memory(),
            Some(MissingSectors::FlagSet {
                device: DISK_DEVICE_ID,
                region: 1,
            }),
            "the bytes of a storage_write with flag bit 2 set",
        ),
        (
            KERNEL_WRITE,
            owned_buffer(),
            None,
            WRITE.refusals.buffer.what.thing,
        ),
    ];
    for (args, memory, missing, what) in rows {
        let mut hv = opened();
        hv.set_sector_source(DISK_DEVICE_ID, 1, Arc::new(SectorBytes(vec![0; 512])));
        assert_eq!(registers(write_at(&mut hv, TICK, &args)), [0, 0, 0]);
        let before = hv.groups().clone();
        let refused = write_refusal(what);
        let answer = complete_write(&mut hv, TICK + REQUEST_TIME.raw(), &memory);
        assert_eq!(answer, Err(refused));
        assert_eq!(hv.refusal(), Some(refused));
        assert_eq!(hv.missing_sectors(), missing.as_ref());
        assert_eq!(hv.groups(), &before, "{what}");
    }
}

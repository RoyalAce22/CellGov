use super::*;
use crate::group::device_bus::{DeviceBusChange, DmaMapping, StorageDeviceOpen, StorageDevicePort};
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::InterruptChange;
use crate::{
    HypercallAnswer, HypercallDisposition, HypercallRequest, Hypervisor, IrqStateBitmapKey,
    IrqStateBitmapRegistration, PausedThread, RunningThreads, SavedMsrs, StorageRequest,
    StorageRequestKind,
};
use cellgov_ps3_abi::lv1::call::{STORAGE_GET_ASYNC_STATUS, STORAGE_SEND_DEVICE_COMMAND};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::storage_device_read::DISK_DEVICE_ID;
use cellgov_ps3_abi::lv1::storage_packet::DRIVE_DEVICE_ID;
use cellgov_ps3_abi::lv1::storage_registration::STORAGE_BUS_ID;

/// The `sc` of the kernel's device command
/// [OFW-4.93 lv2_kernel a:0x80000000000AB390].
const KERNEL_COMMAND_SC: u64 = 0x8000_0000_000A_B390;

const PORT: u64 = 40;
const TICK: u64 = 5_000;
const TIME: u64 = COMMAND_TIME.raw();
const WORDS: u64 = 0x100;
const BLOCK: u64 = 0x200;
const DATA: u64 = 0x1000;
const MAPPED_BYTES: u64 = 0x100;

const QUERY: [u64; 6] = [2, 0x1A, 0x300, 0x40, WORDS, 12];
const PACKET: [u64; 6] = [2, 1, BLOCK, 56, DATA, 8];

/// lv1's status for the sense key 5, the code 24h and the qualifier 0
/// [OFW-4.93 lv1 a:0x263F04-0x263F38].
const INVALID_FIELD: u64 = 0x0205_2400;
const NO_ENTRY: u64 = 0xFFFF_FFFA;

/// A 4.93 hypervisor whose partition opened the drive, mapped a data
/// buffer for it and connected a port to it.
fn opened() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let port = InterruptChange::PortConstructed(EventReceivePort::new(PORT));
    hv.apply_change_unchecked(port.into());
    let changes = [
        DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
            device: DRIVE_DEVICE_ID,
            r5: 1 << 63,
        }),
        DeviceBusChange::DmaRegionMapped(DmaMapping {
            bus: STORAGE_BUS_ID,
            device: DRIVE_DEVICE_ID,
            bus_address: 0xC000_0000,
            lpar_address: DATA,
            length: MAPPED_BYTES,
        }),
        DeviceBusChange::StorageDevicePortConnected(StorageDevicePort {
            device: DRIVE_DEVICE_ID,
            port: PORT,
        }),
    ];
    for change in changes {
        hv.apply_change_unchecked(change.into());
    }
    hv
}

fn write(memory: &mut GuestMemory, address: u64, bytes: &[u8]) {
    let range = ByteRange::new(GuestAddr::new(address), bytes.len() as u64).expect("a range");
    memory.apply_commit(range, bytes).expect("a write");
}

/// The REPORT KEY block that `vsh.self` sends, in the fields that the
/// model reads. The transfer of 8 bytes goes by DMA.
fn report_key() -> [u8; 56] {
    let mut block = [0; 56];
    block[0] = 0xA4;
    block[7] = 0xE0;
    for (at, word) in [(32, 12u32), (36, 1), (40, 8), (44, 3), (48, 1)] {
        block[at..at + 4].copy_from_slice(&word.to_be_bytes());
    }
    block
}

/// Memory that holds the packet block and 0xA5 in each word of a query.
fn memory() -> GuestMemory {
    let mut memory = GuestMemory::new(0x2000);
    write(&mut memory, WORDS, &[0xA5; 12]);
    write(&mut memory, BLOCK, &report_key());
    memory
}

fn call(number: u64, tick: u64, args: &[u64]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..args.len()].copy_from_slice(args);
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs,
        pc: KERNEL_COMMAND_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(tick),
        time_base: 0,
    }
}

fn send(hv: &mut Hypervisor, args: &[u64], memory: &GuestMemory) -> HypercallDisposition {
    hv.dispatch_with(&call(STORAGE_SEND_DEVICE_COMMAND, TICK, args), memory)
}

fn answered(disposition: HypercallDisposition) -> HypercallAnswer {
    match disposition {
        HypercallDisposition::Answered(answer) => answer,
        refused => panic!("{refused:?}"),
    }
}

/// r3, r4 and r5 of the call that takes a status of the drive.
fn status(hv: &mut Hypervisor) -> [u64; 3] {
    let request = call(STORAGE_GET_ASYNC_STATUS, TICK, &[DRIVE_DEVICE_ID]);
    let answer = answered(hv.dispatch(&request));
    let outputs = answer.outputs().expect("the table return");
    assert_eq!(outputs[2..], [0; 5]);
    [answer.r3, outputs[0], outputs[1]]
}

type Completed = Result<(Option<Effect>, Vec<Effect>), HypercallRefusal>;

/// Both parts of the completion at `tick`: the device's own write, and the
/// writes after it.
fn complete(hv: &mut Hypervisor, tick: u64, memory: &GuestMemory) -> Completed {
    let event = StorageCompletion {
        unit: UnitId::new(9),
        tick: GuestTicks::new(tick),
    };
    let (msrs, running) = (SavedMsrs::default(), RunningThreads::default());
    let own = hv.due_sector_write(&event, memory)?;
    let answer = hv.complete_storage_request(&event, memory, &msrs, &running)?;
    Ok((own, answer.expect("a due command").effects))
}

fn zero_words(unit: u64, tick: u64) -> Effect {
    Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(WORDS), 12).expect("the words"),
        bytes: WritePayload::new(vec![0; 12]),
        source: UnitId::new(unit),
        source_time: GuestTicks::new(tick),
    }
}

fn refusal(command: u32, error: UnmodelledError) -> HypercallRefusal {
    HypercallRefusal::StorageCommand {
        unit: UnitId::new(1),
        pc: KERNEL_COMMAND_SC,
        device: DRIVE_DEVICE_ID,
        command,
        what: error.what,
    }
}

#[test]
fn a_command_completes_at_its_time_with_the_event_and_the_drives_status() {
    // Each row: the call, the write of the start, the write of the reply and
    // the status.
    let rows = [
        (
            QUERY,
            vec![zero_words(1, TICK)],
            Some(zero_words(9, TICK + TIME)),
            0,
        ),
        (PACKET, vec![], None, INVALID_FIELD),
    ];
    for (args, started, reply, expected) in rows {
        let memory = memory();
        let mut hv = opened();
        assert_eq!(answered(send(&mut hv, &args, &memory)).effects, started);
        let due = GuestTicks::new(TICK + TIME);
        assert_eq!(hv.groups().storage().next_completion(), Some(due));
        // lv1 takes no waiting request [OFW-4.93 lv1 a:0x255E74-0x255E7C].
        assert_eq!(status(&mut hv), [NO_ENTRY, 0, 0]);
        let early = StorageCompletion {
            unit: UnitId::new(9),
            tick: GuestTicks::new(TICK + TIME - 1),
        };
        assert_eq!(hv.due_sector_write(&early, &memory), Ok(None), "{args:x?}");
        let completed = complete(&mut hv, TICK + TIME, &memory);
        assert_eq!(completed, Ok((reply, vec![])), "{args:x?}");
        assert!(hv.event_receive_ports().is_pending(PORT));
        assert_eq!(hv.groups().storage().next_completion(), None);
        assert_eq!(hv.groups().storage().device_held_tags(2), 0b1);
        assert_eq!(status(&mut hv), [0, 0, expected], "{args:x?}");
        assert_eq!(hv.groups().storage().device_commands().count(), 0);
        assert_eq!(status(&mut hv), [NO_ENTRY, 0, 0]);
    }
}

#[test]
fn a_command_behind_another_starts_at_its_completion_and_takes_its_own_time() {
    // lv1 starts the queued command after the event of the one before it
    // [OFW-4.93 lv1 a:0x27309C-0x2730D8] [OFW-4.93 lv1 a:0x271F7C-0x2720E8].
    let mut memory = memory();
    let mut hv = opened();
    answered(send(&mut hv, &PACKET, &memory));
    // The caller replaces the first block. lv1 copied it at the start.
    write(&mut memory, BLOCK, &[0; 56]);
    for (args, tag) in [(QUERY, 1), (PACKET, 2)] {
        let answer = answered(send(&mut hv, &args, &memory));
        assert_eq!(answer.outputs().map(|outputs| outputs[0]), Some(tag));
        assert_eq!((answer.r3, answer.effects), (0, vec![]), "{args:x?}");
    }
    // The block of the queued packet is valid only from here on.
    write(&mut memory, BLOCK, &report_key());
    let [first, second, third] = [1, 2, 3].map(|count| TICK + count * TIME);
    let next = |hv: &Hypervisor| hv.groups().storage().next_completion();
    let completed = complete(&mut hv, first, &memory);
    assert_eq!(completed, Ok((None, vec![zero_words(9, first)])));
    assert_eq!(status(&mut hv), [0, 0, INVALID_FIELD]);
    assert_eq!(next(&hv), Some(GuestTicks::new(second)));
    let completed = complete(&mut hv, second, &memory);
    assert_eq!(completed, Ok((Some(zero_words(9, second)), vec![])));
    assert_eq!(status(&mut hv), [0, 1, 0]);
    assert_eq!(complete(&mut hv, third, &memory), Ok((None, vec![])));
    assert_eq!(status(&mut hv), [0, 2, INVALID_FIELD]);
    assert_eq!(next(&hv), None);
}

#[test]
fn a_packet_outside_the_declared_drive_is_a_refusal_at_the_start_of_its_command() {
    let block = |at: usize, byte: u8| {
        let mut block = report_key();
        block[at] = byte;
        block
    };
    let valid = report_key();
    let args = |at: usize, value: u64| {
        let mut args = PACKET;
        args[at] = value;
        args
    };
    // Each row: the case, the arguments, the block and the refusal.
    let rows = [
        ("another packet", PACKET, block(0, 0x12), super::PACKET),
        ("another class", PACKET, block(7, 2), super::PACKET),
        ("no packet bytes", PACKET, block(35, 0), SHORT_PACKET),
        // lv1 copies 7 bytes, so the drive gets the key class 0.
        ("no key class", PACKET, block(35, 7), PACKET_LENGTH),
        ("a long packet", PACKET, block(35, 14), PACKET_LENGTH),
        ("no direction", PACKET, block(51, 0), DMA_DIRECTION),
        ("DMA to the drive", PACKET, block(51, 2), DMA_DIRECTION),
        ("a short block", args(3, 55), valid, SHORT_PACKET),
        ("protocol 0", PACKET, block(47, 0), NO_TRANSFER),
        ("protocol 4", PACKET, block(47, 4), NO_TRANSFER),
        ("below the map", args(4, DATA - 8), valid, UNMAPPED_DATA),
        (
            "past the map",
            args(4, DATA + MAPPED_BYTES - 7),
            valid,
            UNMAPPED_DATA,
        ),
        (
            "no bytes at the end of the map",
            args(4, DATA + MAPPED_BYTES),
            block(43, 0),
            UNMAPPED_DATA,
        ),
    ];
    for (row, args, block, error) in rows {
        let refused = refusal(1, error);
        let mut memory = memory();
        write(&mut memory, BLOCK, &block);
        let mut hv = opened();
        let answer = send(&mut hv, &args, &memory);
        assert_eq!(answer, HypercallDisposition::Refused(refused), "{row}");
        // Behind a query, the call gets its tag, and the query's completion
        // refuses the start of the packet.
        let mut hv = opened();
        answered(send(&mut hv, &QUERY, &memory));
        assert_eq!(answered(send(&mut hv, &args, &memory)).r3, 0, "{row}");
        let before = hv.groups().clone();
        let completed = complete(&mut hv, TICK + TIME, &memory);
        assert_eq!(completed, Err(refused), "{row}");
        assert_eq!(hv.refusal(), Some(refused), "{row}");
        assert_eq!(hv.groups(), &before, "{row}");
    }
}

#[test]
fn each_protocol_reaches_the_last_mapped_byte_with_and_without_a_data_length() {
    // For programmed I/O, a data length of 0 skips the test of the data
    // buffer and starts the packet [OFW-4.93 lv1 a:0x272BB4-0x272BC4].
    let last = DATA + MAPPED_BYTES - 8;
    // Each row: the protocol and the data length of the call.
    for (protocol, data_bytes) in [(1, 0), (1, 8), (2, 0), (2, 8), (3, 0), (3, 8)] {
        let row = format!("protocol {protocol}, {data_bytes} bytes");
        let mut memory = memory();
        write(&mut memory, BLOCK + 47, &[protocol]);
        let mut hv = opened();
        let args = [2, 1, BLOCK, 56, last, data_bytes];
        assert_eq!(answered(send(&mut hv, &args, &memory)).r3, 0, "{row}");
        let completed = complete(&mut hv, TICK + TIME, &memory);
        assert_eq!(completed, Ok((None, vec![])), "{row}");
        assert_eq!(status(&mut hv), [0, 0, INVALID_FIELD], "{row}");
    }
}

#[test]
fn data_that_two_mappings_hold_is_a_refusal_when_one_of_them_is_short() {
    // lv1 takes one mapping of the first byte, and fails when it is short
    // [OFW-4.93 lv1 a:0x225B30-0x225B60] [OFW-4.93 lv1 a:0x26A3F0-0x26A3FC].
    let short = HypercallDisposition::Refused(refusal(1, UNMAPPED_DATA));
    // Each row: the bus address and the length of a second mapping of the
    // data, and whether the packet starts. The second mapping comes before
    // or after the full one on the bus.
    let rows = [
        (0xB000_0000, 7, false),
        (0xB000_0000, 8, true),
        (0xD000_0000, 7, false),
        (0xD000_0000, 8, true),
    ];
    for (bus_address, length, starts) in rows {
        let memory = memory();
        let mut hv = opened();
        let second = DeviceBusChange::DmaRegionMapped(DmaMapping {
            bus: STORAGE_BUS_ID,
            device: DRIVE_DEVICE_ID,
            bus_address,
            lpar_address: DATA,
            length,
        });
        hv.apply_change_unchecked(second.into());
        let answer = send(&mut hv, &PACKET, &memory);
        if starts {
            assert_eq!(answered(answer).r3, 0, "{bus_address:#x} {length}");
        } else {
            assert_eq!(answer, short, "{bus_address:#x} {length}");
        }
    }
}

#[test]
fn an_event_that_the_model_does_not_cover_names_the_command() {
    let memory = memory();
    let mut hv = opened();
    // Thread 0 registered no bitmap, so the model does not cover the event.
    let connected = InterruptChange::PlugConnect(EventReceivePort {
        id: PORT,
        connection: Some(IrqStateBitmapKey {
            ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
            thread: 0,
        }),
        plug: 9,
    });
    hv.apply_change_unchecked(connected.into());
    answered(send(&mut hv, &PACKET, &memory));
    let error = UnmodelledError::new(
        "an event on a plug of a thread that registered no interrupt state bitmap",
    );
    let completed = complete(&mut hv, TICK + TIME, &memory);
    assert_eq!(completed, Err(refusal(1, error)));
}

#[test]
fn a_queued_packet_whose_block_the_event_writes_is_a_refusal() {
    // lv1 gives the event before it copies the next block
    // [OFW-4.93 lv1 a:0x27309C-0x2730D8].
    let key = IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 1,
    };
    let refused = Some(refusal(1, EVENT_IN_BLOCK));
    // Each row: the address of the thread's bitmap, whose first doubleword
    // the event of plug 9 writes, and the refusal.
    let rows = [
        (BLOCK - 8, None),
        (BLOCK, refused),
        (BLOCK + 48, refused),
        (BLOCK + 56, None),
    ];
    for (lpar_address, expected) in rows {
        let memory = memory();
        let mut hv = opened();
        for change in [
            InterruptChange::BitmapRegistered(IrqStateBitmapRegistration { key, lpar_address }),
            InterruptChange::ThreadPaused(PausedThread {
                thread: 1,
                decrementer_wakes: false,
                decrementer_expiry: None,
            }),
            InterruptChange::PlugConnect(EventReceivePort {
                id: PORT,
                connection: Some(key),
                plug: 9,
            }),
        ] {
            hv.apply_change_unchecked(change.into());
        }
        answered(send(&mut hv, &QUERY, &memory));
        answered(send(&mut hv, &PACKET, &memory));
        let completed = complete(&mut hv, TICK + TIME, &memory);
        assert_eq!(completed.err(), expected, "{lpar_address:#x}");
    }
}

#[test]
fn the_earlier_due_time_completes_first_and_the_disk_wins_a_tie() {
    let completions = |hv: &Hypervisor| {
        let storage = hv.groups().storage();
        let disk = storage.disk_requests().next().and_then(|r| r.completion);
        let drive = storage.device_commands().next().and_then(|c| c.completion);
        (disk, drive)
    };
    let query_due = TICK + TIME;
    // Each row: the due time of the disk's flush, and whether the disk
    // completes first when both are due.
    for (flush_due, disk_first) in [(query_due, true), (query_due + 1, false)] {
        let memory = memory();
        let mut hv = opened();
        answered(send(&mut hv, &QUERY, &memory));
        let flush = StorageRequest {
            kind: StorageRequestKind::Flush,
            device: DISK_DEVICE_ID,
            tag: 0,
            region: 0,
            start: 0,
            count: 0,
            flags: 0,
            buffer: 0,
            due: GuestTicks::new(flush_due),
            completion: None,
            caller: UnitId::new(1),
            pc: 0x100,
        };
        hv.apply_change_unchecked(StorageChange::DeviceRequested(flush).into());
        let words = Some(zero_words(9, flush_due));
        let steps = if disk_first {
            [(None, (Some(0), None)), (words, (Some(0), Some(0)))]
        } else {
            [(words, (None, Some(0))), (None, (Some(0), Some(0)))]
        };
        for (own, expected) in steps {
            let completed = complete(&mut hv, flush_due, &memory);
            assert_eq!(completed, Ok((own, vec![])), "flush due {flush_due}");
            assert_eq!(completions(&hv), expected, "flush due {flush_due}");
        }
    }
}

//! The ATA command to the disk, which holds it with its reads.

use cellgov_diag::Gap;
use cellgov_ps3_abi::lv1::call::STORAGE_SEND_DEVICE_COMMAND;
use cellgov_ps3_abi::lv1::disk_command::declared_identification;

use super::*;
use crate::answer::unmodelled;
use crate::{IrqStateBitmapRegistration, PausedThread};

/// The `sc` of the kernel's device command
/// [OFW-4.93 lv2_kernel a:0x80000000000AB390].
const KERNEL_COMMAND_SC: u64 = 0x8000_0000_000A_B390;

const BLOCK: u64 = 0x1_8000;

/// The r3 to r8 of the kernel's question about the sectors of the disk
/// [OFW-4.93 lv2_kernel a:0x80000000002A6B98-0x80000000002A6BE8].
const IDENTIFY: [u64; 6] = [DISK_DEVICE_ID, 2, BLOCK, 40, BUFFER_ADDRESS, 512];

/// The command block of that question.
const IDENTIFY_BLOCK: [u8; 40] = {
    let mut block = [0; 40];
    block[11] = 0xEC;
    block[19] = 1;
    block[23] = 1;
    block[26] = 2;
    block
};

/// The memory with `block` as the command block.
fn holding(block: [u8; 40]) -> GuestMemory {
    let mut memory = memory();
    let range = ByteRange::new(GuestAddr::new(BLOCK), 40).expect("the block");
    memory.apply_commit(range, &block).expect("the block write");
    memory
}

/// [`IDENTIFY_BLOCK`] with the byte `value` at `at`.
fn changed(at: usize, value: u8) -> [u8; 40] {
    let mut block = IDENTIFY_BLOCK;
    block[at] = value;
    block
}

/// [`opened`] with the port connected to the disk as well.
fn with_port() -> Hypervisor {
    let mut hv = opened();
    let connected = DeviceBusChange::StorageDevicePortConnected(StorageDevicePort {
        device: DISK_DEVICE_ID,
        port: PORT,
    });
    hv.apply_change_unchecked(connected.into());
    hv
}

fn send(hv: &mut Hypervisor, args: &[u64], memory: &GuestMemory) -> HypercallDisposition {
    let request = HypercallRequest {
        pc: KERNEL_COMMAND_SC,
        ..call(STORAGE_SEND_DEVICE_COMMAND, TICK, args)
    };
    hv.dispatch_with(&request, memory)
}

fn command_refusal(command: u32, what: Gap) -> HypercallRefusal {
    HypercallRefusal::StorageCommand {
        unit: UnitId::new(1),
        pc: KERNEL_COMMAND_SC,
        device: DISK_DEVICE_ID,
        command,
        what,
    }
}

#[test]
fn an_identify_writes_the_declared_data_and_completes_with_the_event_and_status_0() {
    let memory = holding(IDENTIFY_BLOCK);
    let mut hv = with_port();
    assert_eq!(registers(send(&mut hv, &IDENTIFY, &memory)), [0, 0, 0]);
    let due = TICK + REQUEST_TIME.raw();
    let answer = complete_in(&mut hv, due, &memory)
        .expect("a covered completion")
        .expect("a due request");
    // The bus table gives the disk 0x0DF94BB0 sectors.
    let written = Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(BUFFER_ADDRESS), 512).expect("the data"),
        bytes: WritePayload::new(declared_identification(0x0DF9_4BB0).to_vec()),
        source: UnitId::new(9),
        source_time: GuestTicks::new(due),
    };
    assert_eq!(answer.effects, [written]);
    assert!(hv.event_receive_ports().is_pending(PORT));
    assert_eq!(status_of(&mut hv, DISK_DEVICE_ID), [0, 0, 0]);
    assert_eq!(hv.groups().storage().disk_requests().count(), 0);
}

#[test]
fn a_queued_command_takes_its_block_when_the_request_before_it_completes() {
    // The start function copies the block [OFW-4.93 lv1 a:0x26F3F4-0x26F534].
    // Each row: the block at the call, the block at the end of the read, and
    // whether lv1 starts the command.
    let rows = [
        (IDENTIFY_BLOCK, IDENTIFY_BLOCK, true),
        (changed(11, 0x25), IDENTIFY_BLOCK, true),
        (IDENTIFY_BLOCK, changed(11, 0x25), false),
    ];
    for (at_call, at_start, started) in rows {
        let mut hv = opened();
        assert_eq!(registers(read_at(&mut hv, TICK, &KERNEL_READ)), [0, 0, 0]);
        let answer = send(&mut hv, &IDENTIFY, &holding(at_call));
        assert_eq!(registers(answer), [0, 1, 0]);
        let time = REQUEST_TIME.raw();
        let waiting = hv.groups().storage().disk_requests().last();
        assert_eq!(waiting.map(|held| held.due.raw()), Some(TICK + 2 * time));
        let read = complete_in(&mut hv, TICK + time, &holding(at_start));
        let what = "an ATA command to the disk other than IDENTIFY DEVICE";
        let expected = (!started).then(|| command_refusal(2, unmodelled(what)));
        let read = read.map(|answer| answer.is_some());
        assert_eq!(read, expected.map_or(Ok(true), Err), "{:#x}", at_start[11]);
    }
}

#[test]
fn a_queued_command_whose_block_the_event_writes_is_a_refusal() {
    let key = IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 1,
    };
    let what = "a queued ATA command whose block the event of the request before it writes";
    let refused = Some(command_refusal(2, unmodelled(what)));
    // Each row: the address of the thread's bitmap, whose first doubleword
    // the event of plug 9 writes, and the refusal.
    let rows = [
        (BLOCK - 8, None),
        (BLOCK, refused),
        (BLOCK + 32, refused),
        (BLOCK + 40, None),
    ];
    for (lpar_address, expected) in rows {
        let memory = holding(IDENTIFY_BLOCK);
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
        assert_eq!(registers(read_at(&mut hv, TICK, &KERNEL_READ)), [0, 0, 0]);
        assert_eq!(registers(send(&mut hv, &IDENTIFY, &memory)), [0, 1, 0]);
        let completed = complete_in(&mut hv, TICK + REQUEST_TIME.raw(), &memory);
        let completed = completed.map(|answer| answer.is_some());
        let expected = expected.map_or(Ok(true), Err);
        assert_eq!(completed, expected, "{lpar_address:#x}");
    }
}

#[test]
fn a_command_that_the_model_does_not_cover_is_a_refusal_by_name() {
    let transfer = "an IDENTIFY DEVICE to the disk whose block does not name a read of 512 bytes by programmed I/O";
    let unmapped =
        "an IDENTIFY DEVICE to the disk whose data buffer the DMA mappings of the disk do not hold in full";
    let with = |at: usize, value: u64| {
        let mut args = IDENTIFY;
        args[at] = value;
        args
    };
    let past_mapping = BUFFER_ADDRESS + MAPPED_BYTES - 256;
    let rows = [
        (
            with(3, 39),
            IDENTIFY_BLOCK,
            "an ATA command to the disk whose command block is shorter than 40 bytes",
        ),
        (
            with(5, 511),
            IDENTIFY_BLOCK,
            "an ATA command to the disk whose data buffer is shorter than 512 bytes",
        ),
        (
            with(4, 0x2_0000 - 256),
            IDENTIFY_BLOCK,
            "a storage_send_device_command whose data buffer CellGov holds no storage for",
        ),
        (
            with(2, 0x2_0000 - 8),
            IDENTIFY_BLOCK,
            "a storage_send_device_command whose command buffer CellGov holds no storage for",
        ),
        (
            IDENTIFY,
            changed(11, 0x25),
            "an ATA command to the disk other than IDENTIFY DEVICE",
        ),
        (IDENTIFY, changed(19, 3), transfer),
        (IDENTIFY, changed(23, 0), transfer),
        (IDENTIFY, changed(26, 4), transfer),
        (with(4, past_mapping), IDENTIFY_BLOCK, unmapped),
        (with(4, BUFFER_ADDRESS - 512), IDENTIFY_BLOCK, unmapped),
    ];
    for (args, block, what) in rows {
        let mut hv = opened();
        let refused = HypercallDisposition::Refused(command_refusal(2, unmodelled(what)));
        let answer = send(&mut hv, &args, &holding(block));
        assert_eq!(answer, refused, "{args:x?} {block:x?}");
        assert_eq!(hv.groups().storage().disk_requests().count(), 0);
    }
    for id in [0x10, 0x33] {
        let mut hv = opened();
        let what = unmodelled("a storage_send_device_command")
            .needs("a read of the case of its command id");
        let refused = HypercallDisposition::Refused(command_refusal(id, what));
        let answer = send(&mut hv, &with(1, id.into()), &holding(IDENTIFY_BLOCK));
        assert_eq!(answer, refused, "{id:#x}");
    }
}

#[test]
fn a_command_that_fails_a_check_of_the_disk_gets_lv1s_status() {
    let memory = holding(IDENTIFY_BLOCK);
    let mut hv = opened();
    assert_eq!(registers(read_at(&mut hv, TICK, &KERNEL_READ)), [0, 0, 0]);
    // The dispatcher of the disk refuses 1 and 0x1A, which that of the drive
    // accepts, and each id above 0x33
    // [OFW-4.93 lv1 a:0x26F75C-0x26F788] [OFW-4.93 lv1 a:0x26F8A4].
    for id in [1, 0x1A, 0x34, 0x42] {
        let mut args = IDENTIFY;
        args[1] = id;
        let answer = registers(send(&mut hv, &args, &memory));
        assert_eq!(answer, [0xFFFF_FFEF, 1, 0], "{id:#x}");
    }
    for tag in 1..16 {
        let answer = registers(read_at(&mut hv, TICK, &KERNEL_READ));
        assert_eq!(answer, [0, tag, 0]);
    }
    // The tags of the reads are those of the command
    // [OFW-4.93 lv1 a:0x25398C-0x2539CC].
    let answer = registers(send(&mut hv, &IDENTIFY, &memory));
    assert_eq!(answer, [0xFFFF_FFF7, 0, 0]);
}

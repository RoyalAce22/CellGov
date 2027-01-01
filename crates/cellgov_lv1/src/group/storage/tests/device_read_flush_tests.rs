//! The flush of the flash device, which the disk holds with its reads.

use cellgov_ps3_abi::lv1::call::STORAGE_SEND_DEVICE_COMMAND;

use super::*;
use crate::answer::unmodelled;

/// The `sc` of the kernel's device command
/// [OFW-4.93 lv2_kernel a:0x80000000000AB390].
const KERNEL_COMMAND_SC: u64 = 0x8000_0000_000A_B390;

/// The r3 to r8 of the flush in CellGov's run of the 4.93 kernel. The
/// kernel leaves an address in r5 with a command length of 0
/// [OFW-4.93 lv2_kernel a:0x80000000000AB344-0x80000000000AB390].
const KERNEL_FLUSH: [u64; 6] = [FLASH_DEVICE_ID, 0x31, 0x8000_0000_1008_67A0, 0, 0, 0];

fn command_at(hv: &mut Hypervisor, tick: u64, args: &[u64]) -> HypercallDisposition {
    let request = HypercallRequest {
        pc: KERNEL_COMMAND_SC,
        ..call(STORAGE_SEND_DEVICE_COMMAND, tick, args)
    };
    hv.dispatch_with(&request, &memory())
}

#[test]
fn a_flush_waits_behind_a_read_and_completes_with_the_devices_event_and_no_sectors() {
    let mut hv = opened();
    assert_eq!(registers(read_at(&mut hv, TICK, &KERNEL_READ)), [0, 0, 0]);
    let flush = command_at(&mut hv, TICK, &KERNEL_FLUSH);
    assert_eq!(registers(flush), [0, 1, 0]);
    let time = REQUEST_TIME.raw();
    // The read leaves the disk without an event, so the port is clear.
    hv.apply_change_unchecked(StorageChange::DeviceRequestTaken(0).into());
    assert!(!hv.event_receive_ports().is_pending(PORT));
    let due = TICK + 2 * time;
    let waiting = hv.groups().storage().next_disk_request();
    assert_eq!(waiting.map(|flush| flush.due.raw()), Some(due));
    let event = StorageCompletion {
        unit: UnitId::new(9),
        tick: GuestTicks::new(due),
    };
    assert_eq!(hv.due_sector_write(&event, &memory()), Ok(None));
    let (msrs, running) = (SavedMsrs::default(), RunningThreads::default());
    let answer = hv
        .complete_storage_request(&event, &memory(), &msrs, &running)
        .expect("a covered completion")
        .expect("a due request");
    assert_eq!(answer.effects, []);
    assert!(hv.event_receive_ports().is_pending(PORT));
    assert_eq!(status_of(&mut hv, FLASH_DEVICE_ID), [0, 1, 0]);
    assert_eq!(hv.groups().storage().disk_requests().count(), 0);
}

#[test]
fn a_command_other_than_a_flush_with_no_buffer_gets_a_status_or_a_refusal_by_name() {
    // lv1 compares all of r4 with 0x31, and refuses another command before
    // the request takes a tag [OFW-4.93 lv1 a:0x25D768-0x25D78C].
    let mut hv = opened();
    let before = hv.groups().clone();
    for command in [0, 1, 0x1A, 0x30, 0x32, 0xA4, 0xA7, 0x1_0000_0031] {
        let args = [FLASH_DEVICE_ID, command, 0, 0, 0, 0];
        let answer = registers(command_at(&mut hv, TICK, &args));
        assert_eq!(answer, [0xFFFF_FFEF, 0, 0], "{command:#x}");
    }
    let refused = HypercallDisposition::Refused(HypercallRefusal::StorageCommand {
        unit: UnitId::new(1),
        pc: KERNEL_COMMAND_SC,
        device: 4,
        command: 0x31,
        what: unmodelled("a flush of the flash device that names a command or a data buffer"),
    });
    // Each row: r6, the command length, and r8, the data length.
    for (command_bytes, data_bytes) in [(4, 0), (0, 4), (0, 1 << 32)] {
        let args = [
            4,
            0x31,
            BUFFER_ADDRESS,
            command_bytes,
            BUFFER_ADDRESS,
            data_bytes,
        ];
        assert_eq!(command_at(&mut hv, TICK, &args), refused, "{args:x?}");
    }
    assert_eq!(hv.groups(), &before);
}

#[test]
fn a_flush_while_reads_hold_every_tag_gets_the_busy_status() {
    // lv1 tests the tags before the lengths of the buffers
    // [OFW-4.93 lv1 a:0x2539A0-0x2539D4].
    let mut hv = opened();
    for tag in 0..16 {
        let answer = registers(read_at(&mut hv, TICK, &KERNEL_READ));
        assert_eq!(answer, [0, tag, 0]);
    }
    let with_command = [4, 0x31, BUFFER_ADDRESS, 4, 0, 0];
    let with_data = [4, 0x31, 0, 0, BUFFER_ADDRESS, 4];
    for args in [KERNEL_FLUSH, with_command, with_data] {
        let answer = registers(command_at(&mut hv, TICK, &args));
        assert_eq!(answer, [0xFFFF_FFF7, 0, 0], "{args:x?}");
    }
}

#[test]
fn a_flush_reads_the_low_word_of_the_command_length_and_no_address_of_an_empty_buffer() {
    // [OFW-4.93 lv1 a:0x256DDC] [OFW-4.93 lv1 a:0x26F794-0x26F7A0]
    let rows = [
        [4, 0x31, 0, 0, 0, 0],
        [4, 0x31, u64::MAX, 0, u64::MAX, 0],
        [4, 0x31, u64::MAX, 1 << 32, u64::MAX, 0],
    ];
    for args in rows {
        let mut hv = opened();
        let answer = registers(command_at(&mut hv, TICK, &args));
        assert_eq!(answer, [0, 0, 0], "{args:x?}");
        let held = hv.groups().storage().disk_requests().next();
        let kind = held.map(|request| request.kind);
        assert_eq!(kind, Some(StorageRequestKind::Flush), "{args:x?}");
    }
}

#[test]
fn a_flush_whose_event_the_model_does_not_cover_names_the_command() {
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
    assert_eq!(registers(command_at(&mut hv, TICK, &KERNEL_FLUSH)), [0; 3]);
    let refused = HypercallRefusal::StorageCommand {
        unit: UnitId::new(1),
        pc: KERNEL_COMMAND_SC,
        device: 4,
        command: 0x31,
        what: unmodelled(
            "an event on a plug of a thread that registered no interrupt state bitmap",
        ),
    };
    let answer = complete(&mut hv, TICK + REQUEST_TIME.raw());
    assert_eq!(answer, Err(refused));
}

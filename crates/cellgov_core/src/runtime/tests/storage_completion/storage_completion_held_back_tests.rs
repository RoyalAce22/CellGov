//! A hypercall that comes at or after the time of a storage completion, with
//! the clock of another thread before the completion, at it, or at the call.

use cellgov_lv1::StorageDeviceOpen;
use cellgov_ps3_abi::lv1::call::{
    CONNECT_INTERRUPT_EVENT_RECEIVE_PORT, DID_UPDATE_INTERRUPT_MASK,
    DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT, DISCONNECT_IRQ_PLUG_EXT, END_OF_INTERRUPT_EXT,
    STORAGE_GET_ASYNC_STATUS,
};
use cellgov_ps3_abi::lv1::device_bus::STORAGE_BUS;
use cellgov_ps3_abi::lv1::storage_device_read::DISK_DEVICE_ID;

use super::drive::{send_query, DRIVE, QUERY_TAG};
use super::*;

/// The ticks from the end of the `pause` step to the completion.
const EVENT: u64 = 10;

/// The time of the disk request that waits beside a drive command, after the end
/// of each run.
const DISK_DUE: u64 = 1_000_000;

/// The number of the thread that is behind. It has no plug.
const BEHIND: u8 = 2;

/// Opens `device`, connects [`DEVICE_PORT`] to it, and gives it a request with
/// the tag [`QUERY_TAG`] that is due at `due`. A request of the disk or the
/// flash device takes the place of the one that `rt` holds.
fn send_request(rt: &mut Runtime, device: u64, due: u64) {
    let open = DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen { device, r5: 0 });
    rt.hypervisor.apply_change_unchecked(open.into());
    if device == DRIVE {
        return send_query(rt, due);
    }
    rt.set_sector_source(device, 2, Arc::new(SectorBytes(vec![0xA5; 512])));
    let read = StorageRequest {
        device,
        tag: QUERY_TAG,
        // The kernel sets flag bit 2 for the flash device only.
        flags: if device == DEVICE { 4 } else { 0 },
        ..request(due)
    };
    let port = StorageDevicePort {
        device,
        port: DEVICE_PORT,
    };
    let changes: [StateChange; 3] = [
        // The disk would start the other request at the completion, and no DMA
        // mapping holds its buffer.
        StorageChange::DeviceRequestTaken(0).into(),
        DeviceBusChange::StorageDevicePortConnected(port).into(),
        StorageChange::DeviceRequested(read).into(),
    ];
    for change in changes {
        rt.hypervisor.apply_change_unchecked(change);
    }
}

/// The completion of each request of `device` with the tag [`QUERY_TAG`].
fn completions(rt: &Runtime, device: u64) -> Vec<Option<u64>> {
    let storage = rt.hypervisor().groups().storage();
    let commands = (storage.device_commands())
        .map(|command| (command.device, command.tag, command.completion));
    let requests =
        (storage.disk_requests()).map(|request| (request.device, request.tag, request.completion));
    commands
        .chain(requests)
        .filter(|&(of, tag, _)| (of, tag) == (device, QUERY_TAG))
        .map(|(_, _, completion)| completion)
        .collect()
}

#[test]
fn a_call_from_the_tick_of_a_storage_completion_on_runs_after_the_completion() {
    // Thread 1 waits in a `pause`, and the event of the completion raises its
    // plug. Call 249 gives the tag and the status 0, and frees the tag. Call
    // 197 connects the port after the completion, which then has no port.
    // Facts: `topic:lv1.storage.device_completion`,
    // `topic:lv1.storage.status_method_of_the_storage_bus`.
    let mut rows = vec![
        (DRIVE, CONFIGURE_IRQ_STATE_BITMAP, [1, 1, BITMAP + 0x100, 0]),
        (DRIVE, DISCONNECT_IRQ_PLUG_EXT, [1, 1, PLUG, 0]),
        (DRIVE, END_OF_INTERRUPT_EXT, [1, 1, PLUG, 0]),
        (DRIVE, DID_UPDATE_INTERRUPT_MASK, [1, 1, 0, 0]),
    ];
    for device in [DRIVE, DISK_DEVICE_ID, DEVICE] {
        let port = [STORAGE_BUS, device, DEVICE_PORT, 0];
        rows.extend([
            (device, CONNECT_INTERRUPT_EVENT_RECEIVE_PORT, port),
            (device, DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT, port),
            (device, STORAGE_GET_ASYNC_STATUS, [device, 0, 0, 0]),
        ]);
    }
    // The ticks that the other thread ran before the call, and the ticks that
    // the call costs.
    let times = [
        (EVENT - 1, 2 * EVENT),
        (EVENT, 2 * EVENT),
        (2 * EVENT, 2 * EVENT),
        (EVENT - 1, EVENT),
        (EVENT, EVENT),
    ];
    for (device, number, inputs) in rows {
        let connects = number == CONNECT_INTERRUPT_EVENT_RECEIVE_PORT;
        let disconnects = number == DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT;
        let takes = number == STORAGE_GET_ASYNC_STATUS;
        for (ran, cost) in times {
            let row = format!("device {device}, call {number}, ran {ran}, cost {cost}");
            let mut rt = runtime_with_request(DISK_DUE);
            let script = vec![call(SEND_SC, PAUSE, &[1]), Step::Idle(2 * EVENT)];
            let paused = register(&mut rt, 1, script, None);
            // The decrementer stays positive.
            paused.borrow_mut().decrementer = u32::MAX >> 1;
            step(&mut rt);
            let start = rt.time().raw();
            send_request(&mut rt, device, start + EVENT);
            if connects {
                let removed = DeviceBusChange::StorageDevicePortDisconnected(device);
                rt.hypervisor.apply_change_unchecked(removed.into());
            }
            // The other thread continues after the call.
            let script = vec![Step::Idle(ran), Step::AwaitPause];
            register(&mut rt, BEHIND, script, Some(Shared::default()));
            let mut args = [number, 0, 0, 0, 0, 0, 0, 0, 0];
            args[1..5].copy_from_slice(&inputs);
            let script = vec![Step::CallCosting(cost, SEND_SC, args)];
            let (caller, _) = spawn(&mut rt, 0, script, None, KERNEL_MSR, 0);
            for _ in 0..STEP_CAP {
                if rt.registry.has_syscall_return(caller) {
                    break;
                }
                step(&mut rt);
            }

            assert_eq!(rt.hypervisor().refusal(), None, "{row}");
            let status = rt.registry_mut().drain_syscall_return(caller);
            assert_eq!(status, Some(0), "{row}");
            let groups = rt.hypervisor().groups();
            let waits = groups.interrupt().paused().thread(1).is_some();
            assert_eq!(waits, connects, "{row}");
            let port = groups.device_bus().storage_device_port(device);
            assert_eq!(port.is_none(), disconnects, "{row}");
            let kept = if takes { vec![] } else { vec![Some(0)] };
            assert_eq!(completions(&rt, device), kept, "{row}");
            let next = rt.hypervisor().groups().storage().next_completion();
            let other = (device == DRIVE).then_some(GuestTicks::new(DISK_DUE));
            assert_eq!(next, other, "{row}");
            if takes {
                let outputs = rt.registry_mut().drain_register_writes(caller);
                assert!(
                    outputs.starts_with(&[(4, u64::from(QUERY_TAG)), (5, 0)]),
                    "{row}: {outputs:x?}"
                );
            }
        }
    }
}

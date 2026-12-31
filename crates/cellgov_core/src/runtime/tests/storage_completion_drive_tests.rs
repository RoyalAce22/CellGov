//! The runtime completes the controller query of the Blu-ray drive.

use super::*;
use cellgov_lv1::DeviceCommand;

pub(super) const DRIVE: u64 = 2;

/// The tag of the query. Another tag than 0 shows in the r4 of a status call.
pub(super) const QUERY_TAG: u8 = 3;

/// Connects [`DEVICE_PORT`] to the drive, and sends the drive a query that is
/// due at `due`.
pub(super) fn send_query(rt: &mut Runtime, due: u64) {
    let query = DeviceCommand {
        device: DRIVE,
        tag: QUERY_TAG,
        command: 0x1A,
        data: BUFFER,
        data_bytes: 12,
        data_address: BUFFER,
        block: 0,
        block_bytes: 0,
        due: GuestTicks::new(due),
        completion: None,
        caller: CALLER,
        pc: READ_SC,
    };
    let changes: [StateChange; 2] = [
        DeviceBusChange::StorageDevicePortConnected(StorageDevicePort {
            device: DRIVE,
            port: DEVICE_PORT,
        })
        .into(),
        StorageChange::DeviceCommandStarted(query).into(),
    ];
    for change in changes {
        rt.hypervisor.apply_change_unchecked(change);
    }
}

#[test]
fn a_due_drive_query_lands_its_words_and_wakes_the_paused_thread() {
    let mut rt = runtime_with_request(5_000);
    send_query(&mut rt, 1_000);
    let data = ByteRange::new(GuestAddr::new(BUFFER), 12).expect("the data");
    rt.memory
        .apply_commit(data, &[0xFF; 12])
        .expect("the buffer maps");
    let seen = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
    let mut step = rt.step().expect("the pause");
    rt.commit_step(&mut step).expect("commit");
    let woken = rt.step().expect("the step after the wake");
    assert_eq!(woken.unit, step.unit);
    assert_eq!(seen.borrow().interrupts, 1);
    // The words land before the event's status doubleword.
    let writes: Vec<_> = (rt.observations().host_writes.iter())
        .map(|write| (write.range.start().raw(), write.range.length()))
        .collect();
    assert_eq!(writes, [(BUFFER, 12), (BITMAP, 8)]);
    // Facts: `topic:lv1.storage.declared_drive`.
    let words = rt.memory.read(data).expect("the drive's words");
    assert_eq!(words.as_ref(), [0; 12]);
    // The disk request is due later, so it still waits.
    assert_eq!(only_request(&rt), request(5_000));
    let storage = rt.hypervisor().groups().storage();
    let completions: Vec<_> = storage.device_commands().map(|c| c.completion).collect();
    assert_eq!(completions, [Some(0)]);
}

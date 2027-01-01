//! A refusal of a disk completion's event comes after the sectors land.

use super::*;

#[test]
fn a_refused_event_leaves_the_sectors_in_memory_and_the_request_waiting() {
    let mut rt = runtime_with_request(1_000);
    rt.set_sector_source(DEVICE, 2, Arc::new(SectorBytes(vec![0xA5; 512])));
    // Thread 0 registered no bitmap, so the model does not cover the event.
    let connected = InterruptChange::PlugConnect(EventReceivePort {
        id: DEVICE_PORT,
        connection: Some(IrqStateBitmapKey {
            ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
            thread: 0,
        }),
        plug: PLUG as u8,
    });
    rt.hypervisor.apply_change_unchecked(connected.into());
    rt.time = GuestTicks::new(1_000);
    rt.fire_storage_completion();
    let refusal = HypercallRefusal::UnmodelledInput {
        number: STORAGE_READ,
        unit: CALLER,
        pc: READ_SC,
        what: cellgov_diag::Gap::not_modelled(
            cellgov_diag::System::Lv1,
            "an event on a plug of a thread that registered no interrupt state bitmap",
        ),
    };
    assert_eq!(rt.hypervisor().refusal(), Some(refusal));
    assert_eq!(rt.landed_refusal(), Some(StepError::HypercallRefused));
    assert_eq!(only_request(&rt), request(1_000));
    let ports = rt.hypervisor().event_receive_ports();
    assert!(!ports.is_pending(DEVICE_PORT));
    let range = ByteRange::new(GuestAddr::new(BUFFER), 512).expect("the buffer");
    let landed = rt.memory.read(range).expect("the buffer's bytes");
    assert_eq!(landed.as_ref(), [0xA5; 512]);
}

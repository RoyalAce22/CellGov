//! The runtime completes a disk request at its guest time, and the event of
//! the completion wakes the thread of the device's port.

use std::sync::Arc;

use cellgov_lv1::{
    DeviceBusChange, EventReceivePort, InterruptChange, IrqStateBitmapKey,
    IrqStateBitmapRegistration, SectorBytes, SectorSource, SectorSourceError, StateChange,
    StorageChange, StorageDevicePort, StorageRequest, StorageRequestKind,
};
use cellgov_ps3_abi::lv1::call::STORAGE_READ;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_sync::ReservedLine;
use cellgov_time::GuestTicks;
use cellgov_trace::HostWriter;

use super::*;
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::UnsettledHostWrite;

#[path = "storage_completion_drive_tests.rs"]
mod drive;
#[path = "storage_completion_flush_tests.rs"]
mod flush;
#[path = "storage_completion_held_back_tests.rs"]
mod held_back;
#[path = "storage_completion_mask_tests.rs"]
mod mask;
#[path = "storage_completion_refusal_tests.rs"]
mod refusal;
#[path = "storage_completion_running_tests.rs"]
mod running;
#[path = "storage_completion_waiter_tests.rs"]
mod waiter;

const DEVICE: u64 = 4;
const DEVICE_PORT: u64 = 28;
const BUFFER: u64 = 0x1_0000;
const CALLER: UnitId = UnitId::new(7);
const READ_SC: u64 = 0x100;

fn request(due: u64) -> StorageRequest {
    StorageRequest {
        kind: StorageRequestKind::Read,
        device: DEVICE,
        tag: 0,
        region: 2,
        start: 0,
        count: 1,
        flags: 4,
        buffer: BUFFER,
        due: GuestTicks::new(due),
        completion: None,
        caller: CALLER,
        pc: READ_SC,
    }
}

/// A runtime whose disk completes one sector at `due`, for a device whose
/// port is on plug 9 of thread 1.
fn runtime_with_request(due: u64) -> Runtime {
    let mut rt = runtime(PLUG_BIT);
    let key = IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 1,
    };
    let changes: [StateChange; 5] = [
        InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
            key,
            lpar_address: BITMAP,
        })
        .into(),
        InterruptChange::PortConstructed(EventReceivePort::new(DEVICE_PORT)).into(),
        InterruptChange::PlugConnect(EventReceivePort {
            id: DEVICE_PORT,
            connection: Some(key),
            plug: PLUG as u8,
        })
        .into(),
        DeviceBusChange::StorageDevicePortConnected(StorageDevicePort {
            device: DEVICE,
            port: DEVICE_PORT,
        })
        .into(),
        StorageChange::DeviceRequested(request(due)).into(),
    ];
    for change in changes {
        rt.hypervisor.apply_change_unchecked(change);
    }
    rt
}

fn only_request(rt: &Runtime) -> StorageRequest {
    let mut requests = rt.hypervisor().groups().storage().disk_requests();
    let first = requests.next().expect("the request");
    assert_eq!(requests.next(), None);
    first
}

#[test]
fn a_due_request_whose_sectors_no_source_gives_stops_the_run_and_waits() {
    let refusal = HypercallRefusal::UnmodelledInput {
        number: STORAGE_READ,
        unit: CALLER,
        pc: READ_SC,
        what: cellgov_diag::Gap::not_modelled(
            cellgov_diag::System::Lv1,
            "the completion of a storage_read of a storage region that has no sector source",
        ),
    };
    // Each row: the thread, the time of the completion, whether trivial
    // commits take the fast path, the steps before the stop, and whether
    // the last commit lands the refusal. The time warp lands the refusal of
    // a paused thread.
    let rows = [
        ("paused", 1_000, false, 1, false),
        ("running", 2, false, 2, true),
        ("running", 2, true, 2, true),
    ];
    for (row, due, fast, steps, in_commit) in rows {
        let mut rt = runtime_with_request(due);
        if fast {
            rt.set_mode(RuntimeMode::FaultDriven);
            rt.set_trivial_commit_fast_path(true);
        }
        let script = match row {
            "paused" => call(SEND_SC, PAUSE, &[1]),
            _ => Step::AwaitPause,
        };
        let never = Shared::default();
        register(&mut rt, 1, vec![script], Some(never));
        for _ in 0..steps {
            assert_eq!(rt.hypervisor().refusal(), None, "{row}, fast {fast}");
            let mut step = rt.step().expect("a step");
            rt.commit_step(&mut step).expect("commit");
        }
        let landed = rt.hypervisor().refusal().is_some();
        assert_eq!(landed, in_commit, "{row}, fast {fast}");
        assert_eq!(rt.step().err(), Some(StepError::HypercallRefused), "{row}");
        assert_eq!(rt.hypervisor().refusal(), Some(refusal), "{row}");
        assert_eq!(only_request(&rt), request(due), "{row}");
    }
}

#[test]
fn a_due_request_waits_while_the_runtime_holds_a_stop() {
    // A DMA completion of the request's own tick can leave the stop. A
    // refusal of the completion would then replace the name of the stop.
    let mut rt = runtime_with_request(1_000);
    rt.time = GuestTicks::new(1_000);
    rt.unsettled_host_write = Some(UnsettledHostWrite {
        writer: HostWriter::DmaCompletion,
        space: AddressSpaceId::BOOT,
        addr: 0,
        register_file: 0,
        owners: 1,
    });
    rt.fire_storage_completion();
    assert_eq!(rt.landed_refusal(), Some(StepError::HostWriteUnsettled));
    assert_eq!(only_request(&rt), request(1_000));
}

/// A source that makes each byte of a sector when it is read.
#[derive(Debug)]
struct Generated(u8);

impl SectorSource for Generated {
    fn identity(&self) -> [u8; 32] {
        [self.0; 32]
    }

    fn read(&self, _start: u64, sectors: &mut [u8]) -> Result<(), SectorSourceError> {
        sectors.fill(self.0);
        Ok(())
    }
}

#[test]
fn two_sources_with_the_same_bytes_give_the_same_state_hashes() {
    let hashes = |source: Arc<dyn SectorSource>| {
        let mut rt = runtime_with_request(1_000);
        rt.set_sector_source(DEVICE, 2, source);
        register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
        let mut step = rt.step().expect("the pause");
        rt.commit_step(&mut step).expect("commit");
        let before = rt.sync_state_hash();
        rt.time = GuestTicks::new(1_000);
        rt.fire_storage_completion();
        assert_eq!(only_request(&rt).completion, Some(0));
        (before, rt.memory.content_hash(), rt.sync_state_hash())
    };
    let held = hashes(Arc::new(SectorBytes(vec![0xA5; 512])));
    let generated = hashes(Arc::new(Generated(0xA5)));
    let other = hashes(Arc::new(Generated(0x5A)));
    assert_eq!(held, generated);
    // No hash covers a source, so another source shows only when its bytes land.
    assert_eq!(held.0, other.0);
    assert_ne!(held.1, other.1);
}

#[test]
fn a_completion_lands_the_sectors_and_wakes_the_paused_thread() {
    let mut rt = runtime_with_request(1_000);
    let seen = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
    let mut step = rt.step().expect("the pause");
    rt.commit_step(&mut step).expect("commit");
    // The unit that ran last holds a reservation in the buffer.
    let line = ReservedLine::containing(BUFFER);
    rt.reservations_mut().insert_or_replace(step.unit, line);
    let sectors = [0xA5; 512];
    rt.set_sector_source(DEVICE, 2, Arc::new(SectorBytes(sectors.to_vec())));
    // lv1's handler writes DEC = 0 over a negative decrementer.
    seen.borrow_mut().decrementer = u32::MAX;
    rt.time = GuestTicks::new(1_000);
    rt.fire_storage_completion();
    assert_eq!(only_request(&rt).completion, Some(0));
    let range = ByteRange::new(GuestAddr::new(BUFFER), 512).expect("the buffer");
    let landed = rt.memory.read(range).expect("the buffer's bytes");
    assert_eq!(landed.as_ref(), sectors);
    assert!(!rt.reservations().is_held_by(step.unit));
    // The sectors land before the event's status doubleword.
    let writers: Vec<_> = (rt.observations().host_writes.iter())
        .map(|write| (write.writer, write.range.start().raw()))
        .collect();
    let hypervisor = HostWriter::Hypervisor;
    assert_eq!(writers, [(hypervisor, BUFFER), (hypervisor, BITMAP)]);
    assert_eq!(seen.borrow().decrementer_writes, [(0, 1_000)]);
    let woken = rt.step().expect("the step after the wake");
    assert_eq!(woken.unit, step.unit);
    assert_eq!(seen.borrow().interrupts, 1);
}

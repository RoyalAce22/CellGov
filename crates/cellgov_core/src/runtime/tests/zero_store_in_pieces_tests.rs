//! A store of zeros to a region in pieces takes no host memory, and the
//! runtime treats it as any other store.

use super::*;
use crate::scheduler::RoundRobinScheduler;
use cellgov_event::UnitId;
use cellgov_exec::fake_isa::{FakeIsaUnit, FakeOp};
use cellgov_mem::{ByteRange, GuestAddr, PageSize, Region};
use cellgov_time::Budget;
use cellgov_trace::{TraceReader, TraceRecord, TracedEffectKind};

/// The two sides of the border of the first two pieces.
const EDGE: u64 = 0x10_0000;
const SIZE: usize = 0x20_0000;

/// Unit 0 reserves the line below the border. Unit 1 stores zeros over the
/// border, and then ones in the second piece.
fn runtime(region: Region) -> Runtime {
    let mem = GuestMemory::from_regions(vec![region]).expect("one region");
    let mut rt = Runtime::new(mem, Budget::new(1), 100);
    let reserve = FakeOp::ReservationAcquire {
        line_addr: EDGE - 8,
    };
    let zeros = FakeOp::SharedStore {
        addr: EDGE - 8,
        len: 16,
    };
    let ones = FakeOp::SharedStore { addr: EDGE, len: 4 };
    let programs = [
        vec![reserve, FakeOp::LoadImm(0), FakeOp::LoadImm(0), FakeOp::End],
        vec![zeros, FakeOp::LoadImm(1), ones, FakeOp::End],
    ];
    for program in programs {
        rt.registry_mut()
            .register_with(|id| FakeIsaUnit::new(id, program.clone()));
    }
    rt
}

fn drive(rt: &mut Runtime, steps: usize) {
    for _ in 0..steps {
        let mut step = rt.step().expect("a runnable unit");
        rt.commit_step(&mut step).expect("a valid commit");
    }
}

fn in_pieces() -> Region {
    Region::in_pieces(0, SIZE, "main", PageSize::Page1M)
}

#[test]
fn a_store_of_zeros_is_traced_and_ends_the_reservation_as_in_a_flat_region() {
    let mut rt = runtime(in_pieces());
    drive(&mut rt, 1);
    assert!(rt.reservations.is_held_by(UnitId::new(0)));
    drive(&mut rt, 1);
    assert!(!rt.reservations.is_held_by(UnitId::new(0)));
    let stores = TraceReader::new(rt.trace().bytes())
        .map(|r| r.expect("the runtime's own stream decodes"))
        .filter(|r| {
            matches!(
                r,
                TraceRecord::EffectEmitted {
                    kind: TracedEffectKind::SharedWriteIntent,
                    ..
                }
            )
        });
    assert_eq!(stores.count(), 1);

    let mut flat = runtime(Region::new(0, SIZE, "main", PageSize::Page1M));
    drive(&mut flat, 2);
    assert_eq!(rt.trace().bytes(), flat.trace().bytes());
}

#[test]
fn a_restore_brings_back_the_pieces_of_the_snapshot() {
    let mut rt = runtime(in_pieces());
    drive(&mut rt, 2);
    let snap = rt.snapshot();
    let before = rt.memory().content_hash();
    let word = ByteRange::new(GuestAddr::new(EDGE), 4).expect("a word");

    drive(&mut rt, 4);
    let after = rt.memory().content_hash();
    assert_ne!(after, before);
    assert_eq!(rt.memory().read(word).as_deref(), Some(&[1; 4][..]));

    rt.restore_into(&snap);
    rt.set_scheduler(RoundRobinScheduler::new());
    assert_eq!(rt.memory().read(word).as_deref(), Some(&[0; 4][..]));
    assert_eq!(rt.memory().content_hash(), before);
    drive(&mut rt, 4);
    assert_eq!(rt.memory().content_hash(), after);
}

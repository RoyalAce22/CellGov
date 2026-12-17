//! What a PPE thread with no sibling runnable reads of its siblings: the
//! data ERAT entries of the blocked thread it took entries from last.

use crate::runtime::state::Runtime;
use cellgov_exec::{DeratClass, FakeIsaUnit, FakeOp, PpeIssuePressure};
use cellgov_mem::GuestMemory;
use cellgov_time::Budget;

#[test]
fn a_thread_alone_reads_the_entries_of_the_blocked_thread_it_took_last() {
    let mut derat = PpeIssuePressure::NONE.derat;
    derat[0] = DeratClass {
        ways: 1,
        uses: 1,
        ..DeratClass::EMPTY
    };
    let entries = PpeIssuePressure {
        derat,
        ..PpeIssuePressure::NONE
    };
    let mut rt = Runtime::new(GuestMemory::new(0x1000), Budget::new(1), 10_000);
    let mut unit = |program: Vec<FakeOp>| {
        rt.register_unit_with(|id| FakeIsaUnit::new(id, program).as_ppe_thread())
    };
    let receiver = unit(vec![FakeOp::LoadImm(1); 4]);
    let sibling = unit(vec![FakeOp::SetPpePressure(entries), FakeOp::LoadImm(1)]);
    for _ in 0..4 {
        let Ok(mut step) = rt.step() else { break };
        rt.commit_step(&mut step).expect("the step commits");
    }
    let alone = rt.ppe_siblings(receiver, &[receiver]);
    assert_eq!(alone.count, 0);
    assert_eq!(
        alone.pressure,
        PpeIssuePressure {
            derat,
            derat_source: Some(sibling),
            ..PpeIssuePressure::NONE
        },
        "the receiver took the sibling's entries last"
    );
    let fresh =
        rt.register_unit_with(|id| FakeIsaUnit::new(id, vec![FakeOp::LoadImm(1)]).as_ppe_thread());
    let unseen = rt.ppe_siblings(fresh, &[fresh]);
    assert_eq!(
        unseen.pressure,
        PpeIssuePressure::NONE,
        "a thread that took no entries reads none"
    );
}

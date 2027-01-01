//! The invariant breaks that a child's init pass logs between two steps.

use cellgov_core::AddressSpaceId;
use cellgov_diag::Level;
use cellgov_mem::GuestMemory;
use cellgov_ppu::PpuExecutionUnit;
use cellgov_time::Budget;

use super::*;
use crate::step_loop::run_support::Log;
use crate::Stream;

#[test]
fn a_break_of_an_init_pass_is_reported_once_and_left_to_no_later_step() {
    let mut rt = Runtime::new(GuestMemory::new(0x1000), Budget::new(1), 10);
    let primary_unit = rt.register_unit_with(PpuExecutionUnit::new);
    rt.set_unit_status_override(primary_unit, UnitStatus::Blocked);
    let pending = PendingChildInit {
        pid: 0x100_0300,
        space: AddressSpaceId::new(1),
        primary_unit,
        init_token: 0,
    };
    let module = PrxLoadInfo {
        name: "module".to_owned(),
        stem: "libmodule".to_owned(),
        base: 0,
        data_end: 0,
        toc: 0,
        relocs_applied: 0,
        module_start: None,
        module_stop: None,
    };
    let plan = ChildInitPlan {
        prx_modules: vec![module],
        tls: TlsArea::above(0).expect("a page at 0 is in range"),
        stack_pointer: 0,
        run_hle_stubbed: false,
        ppu_tap: None,
        profile_mode: false,
    };
    let log: Rc<Log> = Rc::default();
    let sink: Rc<dyn BootSink> = Rc::clone(&log) as _;
    run_child_init(&mut rt, &pending, plan, &sink).expect("no module runs");

    assert_eq!(
        log.texts("lv2_invariant_break").len(),
        1,
        "the pass reports its break"
    );
    assert_eq!(rt.lv2_host().pending_invariant_breaks().len(), 1);
    // A run can end here, before a step takes the break.
    report_pending_breaks(&mut rt, sink.as_ref());
    // The next step takes the break for the trace.
    let mut step = rt.step().expect("a step");
    rt.commit_step(&mut step).expect("a commit");
    assert!(rt.lv2_host().pending_invariant_breaks().is_empty());
    assert_eq!(rt.observations().invariant_breaks, []);

    let records = log.records.borrow();
    let breaks: Vec<_> = records
        .iter()
        .filter(|(_, record)| record.event.name == "lv2_invariant_break")
        .map(|(stream, record)| (*stream, record.level, record.at.thread))
        .collect();
    assert_eq!(breaks, [(Stream::Warnings, Level::Error, None)]);
}

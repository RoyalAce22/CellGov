//! The records of the system calls of a module_start.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use cellgov_core::AddressSpaceId;
use cellgov_diag::{Event, Record};
use cellgov_exec::{ExecutionStepResult, LocalDiagnostics, YieldReason};
use cellgov_time::InstructionCost;

use super::tty_tests::run_code;
use super::ModuleStartStats;
use crate::{BootSink, GuestStream, Stream};

#[derive(Default)]
struct Events(RefCell<Vec<Event>>);

impl BootSink for Events {
    fn record(&self, _stream: Stream, record: &Record) {
        self.0.borrow_mut().push(record.event.clone());
    }
    fn guest_text(&self, _stream: GuestStream, _bytes: &[u8]) {}
}

/// Calls `sys_process_getpid` once and `sys_process_getppid` two times, and
/// returns.
const THREE_CALLS: [u32; 6] = [
    0x3960_0001, // li r11, 1
    0x4400_0002, // sc
    0x3960_0012, // li r11, 18
    0x4400_0002, // sc
    0x4400_0002, // sc
    0x4E80_0020, // blr
];

#[test]
fn a_module_start_reports_its_calls_by_name_and_the_most_frequent_first() {
    let sink = Rc::new(Events::default());
    run_code("calls", &THREE_CALLS, |_| {}, sink.clone());
    let events = sink.0.borrow();
    let table = events.iter().find(|e| e.name == "module_start_syscalls");
    assert_eq!(
        cellgov_log::message(table.expect("the table")),
        "module_start: LV2 syscalls:\n         2x  sys_process_getppid (18)\n         \
         1x  sys_process_getpid (1)"
    );
}

#[test]
fn a_hypercall_in_a_module_start_is_not_a_system_call() {
    let mut stats = ModuleStartStats::new(0);
    // Hypercall 22 has the number of `sys_process_exit`.
    for (number, lev) in [(1, 0), (22, 1), (0x1_0000, 1)] {
        let result = ExecutionStepResult {
            yield_reason: YieldReason::Syscall,
            consumed_cost: InstructionCost::new(1),
            local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(0x40, 0, lev),
            fault: None,
            syscall_args: Some([number, 0, 0, 0, 0, 0, 0, 0, 0]),
        };
        stats.record_step(AddressSpaceId::BOOT, &result);
    }
    assert_eq!(stats.steps, 3);
    assert_eq!(stats.lv2_calls, BTreeMap::from([(1, 1)]));
    assert_eq!(stats.hle_calls, BTreeMap::new());
    assert_eq!(stats.sc_ring.iter().collect::<Vec<_>>(), [(1, 0x40)]);
}

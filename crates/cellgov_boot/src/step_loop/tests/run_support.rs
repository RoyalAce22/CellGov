//! A run of the step loop for a test, with its records and its history.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Instant;

use cellgov_core::Runtime;
use cellgov_diag::Record;
use cellgov_log::RecentCalls;

use crate::manifest::CheckpointTrigger;
use crate::step_loop::{step_loop, PcRing, RunEnd, StepLoopCtx};
use crate::{BootSink, ChildInitPlans, GuestStream, Stream};

/// Each record and each guest text of a run, and its history.
#[derive(Default)]
pub(crate) struct Log {
    pub(crate) records: RefCell<Vec<(Stream, Record)>>,
    pub(crate) text: RefCell<Vec<u8>>,
    pub(crate) recent: RecentCalls,
}

impl BootSink for Log {
    fn record(&self, stream: Stream, record: &Record) {
        self.records.borrow_mut().push((stream, record.clone()));
    }
    fn guest_text(&self, _: GuestStream, bytes: &[u8]) {
        self.text.borrow_mut().extend_from_slice(bytes);
    }
    fn recent_calls(&self) -> Option<&RecentCalls> {
        Some(&self.recent)
    }
}

impl Log {
    /// The whole history of the run.
    pub(crate) fn history(&self) -> String {
        self.recent.text().expect("a history")
    }

    /// The text of each record with the event `name`.
    pub(crate) fn texts(&self, name: &str) -> Vec<String> {
        let records = self.records.borrow();
        let named = records.iter().filter(|(_, r)| r.event.name == name);
        named.map(|(_, r)| cellgov_log::message(&r.event)).collect()
    }
}

/// Runs `rt` with [`step_loop`] until it ends. `child_init` has the staged
/// children.
pub(crate) fn run_to_end(rt: &mut Runtime, child_init: &ChildInitPlans, log: &Rc<Log>) -> RunEnd {
    let mut ctx = StepLoopCtx {
        steps: &mut 0,
        hle_calls: &mut BTreeMap::new(),
        insn_coverage: &mut BTreeMap::new(),
        trace: false,
        timing: &mut None,
        loop_start: Instant::now(),
        pc_ring: PcRing::new(),
        last_tty: None,
        last_exit: None,
        pc_hits: &mut BTreeMap::new(),
        checkpoint: CheckpointTrigger::ProcessExit,
        tty_oob_count: 0,
        bogus_fd_count: 0,
        dump_mem_fault_ranges: &[],
        obs_null_sink: false,
        child_init,
        progress: &(),
        sink: Rc::clone(log) as _,
    };
    step_loop(rt, &mut ctx).expect("the loop runs")
}

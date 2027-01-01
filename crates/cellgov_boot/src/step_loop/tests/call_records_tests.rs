//! The system calls in the log are those in the trace of the same run.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Instant;

use cellgov_compare::BootOutcome;
use cellgov_core::{Runtime, RuntimeMode};
use cellgov_diag::{Level, Record, Value};
use cellgov_log::SystemCall;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::lv2::syscall::{
    PROCESS_EXIT, PROCESS_GETPID, TIMER_CREATE, TIMER_USLEEP, TTY_READ,
};
use cellgov_time::Budget;
use cellgov_trace::{TraceReader, TraceRecord};

use crate::manifest::CheckpointTrigger;
use crate::step_loop::{step_loop, PcRing, StepLoopCtx, SyscallRing};
use crate::{BootSink, ChildInitPlans, GuestStream, Stream};

/// A number that CellGov's LV2 does not know.
const UNKNOWN: u64 = 900;

/// Each call of the program, with its r3. The sleep blocks its thread.
const CALLS: [(u64, u64); 7] = [
    (PROCESS_GETPID, 0),
    (TTY_READ, 0),
    (TIMER_USLEEP, 50),
    (TIMER_CREATE, 0x800),
    (UNKNOWN, 1),
    (UNKNOWN, 2),
    (PROCESS_EXIT, 0),
];

/// Each record of a run.
#[derive(Default)]
struct Log(RefCell<Vec<(Stream, Record)>>);

impl BootSink for Log {
    fn record(&self, stream: Stream, record: &Record) {
        self.0.borrow_mut().push((stream, record.clone()));
    }
    fn guest_text(&self, _: GuestStream, _: &[u8]) {}
}

/// `li r3`, `li r11` and `sc` for each of [`CALLS`].
fn runtime() -> Runtime {
    let mut mem = GuestMemory::new(0x1000);
    let li = |rt: u32, value: u64| 0x3800_0000 | (rt << 21) | value as u32;
    let words = CALLS
        .iter()
        .flat_map(|&(number, r3)| [li(3, r3), li(11, number), 0x4400_0002]);
    for (word, at) in words.zip((0u64..).step_by(4)) {
        let range = ByteRange::new(GuestAddr::new(at), 4).expect("range");
        mem.apply_commit(range, &word.to_be_bytes())
            .expect("mapped");
    }
    let mut rt = Runtime::new(mem, Budget::new(100), 1_000);
    rt.set_mode(RuntimeMode::FullTrace);
    rt.register_unit_with(PpuExecutionUnit::new);
    rt
}

fn run(rt: &mut Runtime) -> Vec<(Stream, Record)> {
    let log = Rc::new(Log::default());
    let sink: Rc<dyn BootSink> = log.clone();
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
        syscall_ring: SyscallRing::new(),
        pc_hits: &mut BTreeMap::new(),
        checkpoint: CheckpointTrigger::ProcessExit,
        tty_oob_count: 0,
        bogus_fd_count: 0,
        dump_mem_fault_ranges: &[],
        obs_null_sink: false,
        child_init: &ChildInitPlans::default(),
        progress: &(),
        sink,
    };
    let (_, outcome) = step_loop(rt, &mut ctx).expect("the loop runs");
    assert_eq!(outcome, BootOutcome::ProcessExit);
    drop(ctx);
    log.0.take()
}

fn text(record: &Record, field: &str) -> String {
    match record.event.field(field) {
        Some(Value::Text(text)) => text.to_string(),
        other => panic!("{field} is {other:?} in {record:?}"),
    }
}

#[test]
fn the_log_holds_each_system_call_of_the_trace_in_its_order() {
    let mut rt = runtime();
    let records = run(&mut rt);
    let logged: Vec<_> = records
        .iter()
        .filter(|(_, record)| record.event.name.starts_with("call"))
        .filter(|(_, record)| record.event.name != "call_return")
        .map(|(_, record)| (text(record, "name"), text(record, "args")))
        .collect();
    let traced: Vec<_> = TraceReader::new(rt.trace().bytes())
        .filter_map(|record| match record.expect("decode") {
            TraceRecord::SyscallEntered { num, args, .. } => {
                let args = args.map(|arg| format!("0x{arg:x}")).join(" ");
                let call = SystemCall(num);
                let nameless = || format!("system call {num}");
                let name = call.name().map_or_else(nameless, |_| call.to_string());
                Some((name, args))
            }
            _ => None,
        })
        .collect();
    assert_eq!(logged, traced);
    assert_eq!(logged.len(), CALLS.len());
}

#[test]
fn a_run_reports_a_handled_a_stubbed_and_a_missing_system_call() {
    let records = run(&mut runtime());
    let levels: Vec<_> = records
        .iter()
        .filter(|(_, record)| record.event.name.starts_with("call"))
        .map(|(stream, record)| (record.event.name, *stream, record.level))
        .collect();
    let detail = |name| (name, Stream::LogOnly, Level::Debug);
    assert_eq!(
        levels,
        [
            detail("call"),
            // The trace gives `sys_tty_read` the `Unsupported` label.
            detail("call"),
            detail("call"),
            // The sleep ends.
            detail("call_return"),
            ("call_with_gap", Stream::Warnings, Level::Warn),
            ("call_with_gap", Stream::Warnings, Level::Error),
            ("call_with_gap", Stream::Warnings, Level::Error),
            detail("call"),
        ]
    );
}

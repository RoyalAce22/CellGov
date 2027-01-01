use std::cell::RefCell;

use cellgov_diag::{Record, Value};
use cellgov_event::UnitId;
use cellgov_exec::{InterruptRecord, LocalDiagnostics, YieldReason};
use cellgov_log::RECENT_CALLS;
use cellgov_ppu::supervisor::{SlbEntry, SupervisorState};
use cellgov_ps3_abi::hw::ppu_interrupt::VECTOR_SYSTEM_CALL;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_SF, SLB_VALID};
use cellgov_time::InstructionCost;

use super::*;
use crate::GuestStream;

#[derive(Default)]
struct Records(RefCell<Vec<Record>>, RecentCalls);

impl BootSink for Records {
    fn record(&self, stream: Stream, record: &Record) {
        assert_eq!((stream, record.level), (Stream::LogOnly, Level::Debug));
        self.0.borrow_mut().push(record.clone());
    }
    fn guest_text(&self, _: GuestStream, _: &[u8]) {}
    fn recent_calls(&self) -> Option<&RecentCalls> {
        Some(&self.1)
    }
}

/// Checks that the history `text` has each call of `said`, with the same end.
fn check_history(said: &[Said], text: Option<&str>) {
    let mut ends = Vec::new();
    let mut open = Vec::new();
    for said in said {
        match *said {
            Said::Return(_, _, from, to, _) => {
                ends.push((" returned ", format!("step {from} to {to}")));
            }
            Said::Open(PPU_THREAD_EXIT, step, _) => {
                ends.push((" did not return: ", format!("step {step}")));
            }
            Said::Open(_, step, NOT_SEEN) | Said::OpenInUnknownSpace(_, step, NOT_SEEN) => {
                open.push(format!("step {step}"));
            }
            Said::Open(_, step, end) | Said::OpenInUnknownSpace(_, step, end) => {
                ends.push((end, format!("step {step} to ")));
            }
            Said::Ambiguous(..) | Said::UnknownSpace(_) => {}
        }
    }
    let text = text.unwrap_or("recent calls: none");
    let (ended, unended) = text.split_once("\nno return seen:").unwrap_or((text, ""));
    let steps = |line: &str| line.rsplit_once(", ").map(|(_, steps)| steps.to_owned());
    let shown: Vec<_> = unended.lines().skip(1).filter_map(steps).collect();
    assert_eq!(shown, open, "{text}");
    let ended: Vec<&str> = ended.lines().skip(1).collect();
    assert_eq!(ended.len(), ends.len().min(RECENT_CALLS), "{text}");
    for (end, steps) in &ends[ends.len() - ended.len()..] {
        let mut lines = ended.iter();
        let found = lines.any(|line| line.contains(end) && format!("{line} ").contains(steps));
        assert!(found, "{end}{steps} in {text}");
    }
}

/// The values of one record that a test checks.
#[derive(Debug, PartialEq)]
enum Said {
    /// The call number, the value, the steps of the call and the return, and
    /// the hardware thread that returned.
    Return(u64, u64, u64, u64, u8),
    /// The call number, the step of the call, and its end.
    Open(u64, u64, &'static str),
    /// As [`Self::Open`], for a call with no known address space.
    OpenInUnknownSpace(u64, u64, &'static str),
    /// The value, and the numbers and steps of the calls that match.
    Ambiguous(u64, Vec<(u64, u64)>),
    /// The value.
    UnknownSpace(u64),
}

/// The number of `text`, which is `name (number)` or the number alone.
fn number_in(text: &str) -> u64 {
    let number = text.rsplit_once(" (").map_or(text, |(_, number)| number);
    let number = number.trim_end_matches(')');
    let parsed = match number.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => number.parse(),
    };
    parsed.unwrap_or_else(|e| panic!("{text:?}: {e}"))
}

impl Said {
    fn of(record: &Record) -> Self {
        let number = |event: &Event, name: &str| match event.field(name) {
            Some(Value::Unsigned(value)) => *value,
            Some(Value::Text(text)) => number_in(text),
            other => panic!("{name} is {other:?} in {event:?}"),
        };
        let event = &record.event;
        let value = |name: &str| number(event, name);
        let Some(Thread::Hardware(thread)) = record.at.thread else {
            panic!("no hardware thread in {record:?}");
        };
        match event.name {
            "system_call_return" => {
                assert_eq!(record.at.step, value("to"));
                Self::Return(
                    value("call"),
                    value("value"),
                    value("from"),
                    value("to"),
                    thread,
                )
            }
            "system_call_open" => {
                let ends = [End::NotSeen, End::Missed, End::Unclear].map(End::text);
                let end = event.field("end");
                let end = ends
                    .into_iter()
                    .find(|&text| end == Some(&Value::Text(text.into())));
                let open = match event.field("vsid") {
                    Some(_) => Self::Open,
                    None => Self::OpenInUnknownSpace,
                };
                open(value("call"), value("step"), end.expect("an end"))
            }
            "system_call_return_ambiguous" => {
                assert_eq!(value("count"), event.rows.len() as u64);
                let calls = event.rows.iter();
                let calls = calls.map(|row| (number(row, "call"), number(row, "step")));
                Self::Ambiguous(value("value"), calls.collect())
            }
            "system_call_return_unknown_space" => Self::UnknownSpace(value("value")),
            name => panic!("an event {name}"),
        }
    }
}

fn said(sink: &Records) -> Vec<Said> {
    sink.0.borrow().iter().map(Said::of).collect()
}

/// A thread of a program.
#[derive(Clone, Copy)]
struct Caller {
    r1: u64,
    r13: u64,
    vsid: Option<u64>,
}

const A: Caller = Caller {
    r1: 0xD000_1000,
    r13: 0x1_0000,
    vsid: Some(0x4000_000D),
};
const B: Caller = Caller {
    r1: 0xD000_2000,
    r13: 0x2_0000,
    ..A
};
/// The thread of another process, with the addresses of [`A`].
const OTHER_PROCESS: Caller = Caller {
    vsid: Some(0x6000_000D),
    ..A
};
/// A thread that got the stack of [`A`].
const SAME_STACK: Caller = Caller { r1: A.r1, ..B };
const NO_R13: Caller = Caller { r13: 0, ..A };
const NO_SEGMENT: Caller = Caller { vsid: None, ..A };

/// What a step of hardware thread 0 or 1 does.
#[derive(Clone, Copy)]
enum Do {
    /// Makes the call with this number.
    Call(u8, Caller, u64),
    /// Returns this value from the call with this number.
    Return(u8, Caller, u64, u64),
    /// Enters the program at the start of a thread.
    Start(u8, Caller),
}
use Do::{Call, Return, Start};

/// The address of the `sc` that makes the call `number`.
fn sc_of(number: u64) -> u64 {
    0x1_0000 + 8 * number
}

/// The records of a run whose step `n` is the entry `n - 1` of `steps`. Also
/// checks that the history of the run has the same ends.
fn records_of(steps: &[Do]) -> Vec<Said> {
    let sink = Records::default();
    let mut log = SystemCallLog::new(&sink, "4.93");
    let enter = |pc, by: Caller, r3| ProblemStateEntry {
        pc,
        r1: by.r1,
        r3,
        r13: by.r13,
        vsid: by.vsid,
    };
    for (step, what) in (1..).zip(steps) {
        match *what {
            Call(thread, by, number) => {
                let pc = sc_of(number);
                log.call(OpenCall {
                    call: KernelSystemCall { number, pc, step },
                    args: [0; 8],
                    thread,
                    return_pc: pc + 4,
                    r1: by.r1,
                    r13: by.r13,
                    vsid: by.vsid,
                    entered_since: false,
                });
            }
            Return(thread, by, number, value) => {
                log.enter(thread, &enter(sc_of(number) + 4, by, value), step);
            }
            Start(thread, by) => log.enter(thread, &enter(0x9000, by, 0), step),
        }
    }
    log.finish(steps.len());
    let said = said(&sink);
    check_history(&said, sink.1.text().as_deref());
    said
}

const NOT_SEEN: &str = "no return seen";
const MISSED: &str = "return missed";
const UNCLEAR: &str = "return unclear";

#[test]
fn a_return_goes_to_the_call_of_its_thread_and_every_other_call_says_what_is_known_of_its_end() {
    let exit = PPU_THREAD_EXIT;
    let cases: Vec<(&str, Vec<Do>, Vec<Said>)> = vec![
        (
            "a kernel returns from a call that the run did not see",
            vec![Return(0, A, 100, 7)],
            vec![],
        ),
        (
            "a new thread has the r13 of one that exited",
            vec![
                Call(0, A, exit),
                Start(0, A),
                Call(0, A, 100),
                Return(0, A, 100, 7),
            ],
            vec![Said::Return(100, 7, 3, 4, 0), Said::Open(exit, 1, NOT_SEEN)],
        ),
        (
            "a new thread has the r13 of one that is gone in its call",
            vec![Call(0, A, 100), Start(0, A), Call(0, A, 101)],
            vec![Said::Open(100, 1, UNCLEAR), Said::Open(101, 3, NOT_SEEN)],
        ),
        (
            "a thread starts while another one is in a call",
            vec![Call(0, A, 100), Start(0, B), Return(1, A, 100, 7)],
            vec![Said::Return(100, 7, 1, 3, 1)],
        ),
        (
            "no SLB entry holds the segment of r1 at the call",
            vec![
                Call(0, NO_SEGMENT, 100),
                Return(0, A, 100, 7),
                Call(0, NO_SEGMENT, 101),
            ],
            vec![
                Said::OpenInUnknownSpace(100, 1, NOT_SEEN),
                Said::OpenInUnknownSpace(101, 3, NOT_SEEN),
            ],
        ),
        (
            "no SLB entry holds the segment of r1 at the return",
            vec![Call(0, A, 100), Return(0, NO_SEGMENT, 100, 7)],
            vec![Said::UnknownSpace(7), Said::Open(100, 1, NOT_SEEN)],
        ),
        (
            "r13 is 0",
            vec![
                Call(0, NO_R13, 100),
                Call(0, NO_R13, 101),
                Return(0, NO_R13, 101, 7),
            ],
            vec![Said::Return(101, 7, 2, 3, 0), Said::Open(100, 1, NOT_SEEN)],
        ),
        (
            "the run does not see the return of the first call",
            vec![Call(0, A, 100), Call(1, A, 101), Return(1, A, 101, 7)],
            vec![Said::Open(100, 1, MISSED), Said::Return(101, 7, 2, 3, 1)],
        ),
        (
            "two calls end in the other order",
            vec![
                Call(0, A, 100),
                Call(1, B, 100),
                Return(1, B, 100, 7),
                Return(0, A, 100, 8),
            ],
            vec![Said::Return(100, 7, 2, 3, 1), Said::Return(100, 8, 1, 4, 0)],
        ),
        (
            "two calls have the same caller",
            vec![
                Call(0, A, 100),
                Call(0, SAME_STACK, 100),
                Return(0, SAME_STACK, 100, 7),
                Call(0, SAME_STACK, 101),
            ],
            vec![
                Said::Ambiguous(7, vec![(100, 1), (100, 2)]),
                Said::Open(100, 2, UNCLEAR),
                Said::Open(100, 1, NOT_SEEN),
                Said::Open(101, 4, NOT_SEEN),
            ],
        ),
        (
            "two processes have the same addresses and the same r13",
            vec![
                Call(0, A, 100),
                Call(1, OTHER_PROCESS, 100),
                Return(0, OTHER_PROCESS, 100, 7),
                Return(1, A, 100, 8),
            ],
            vec![Said::Return(100, 7, 2, 3, 0), Said::Return(100, 8, 1, 4, 1)],
        ),
    ];
    for (name, steps, expected) in cases {
        assert_eq!(records_of(&steps), expected, "{name}");
    }
}

#[test]
fn a_call_that_blocks_before_many_others_is_still_there_at_the_end() {
    let mut steps = vec![Call(0, A, 100)];
    for number in 200..500 {
        steps.extend([Call(1, B, number), Return(1, B, number, 0)]);
    }
    let records = records_of(&steps);
    assert_eq!(records.len(), 301);
    assert_eq!(records.last(), Some(&Said::Open(100, 1, NOT_SEEN)));
}

#[test]
fn a_step_gives_its_return_before_its_call_and_a_call_of_the_kernel_itself_is_not_taken() {
    let segment = A.r1 & 0xF000_0000;
    let mut supervisor = SupervisorState::new(MSR_SF);
    supervisor.slb[3] = SlbEntry {
        esid_v: segment | SLB_VALID,
        vsid_flags: A.vsid.expect("a VSID") << 12,
    };
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    unit.state_mut().set_supervisor(Some(supervisor));
    unit.state_mut().set_gpr(1, A.r1);
    unit.state_mut().set_gpr(13, A.r13);

    let sink = Records::default();
    let mut log = SystemCallLog::new(&sink, "4.93");
    let memory = GuestMemory::new(0x1000);
    let mut step = |step, number, srr1, entry| {
        let pc = sc_of(number);
        let interrupt = InterruptRecord {
            vector: VECTOR_SYSTEM_CALL,
            srr0: pc + 4,
            srr1,
            dsisr: None,
            dar: None,
        };
        let result = ExecutionStepResult {
            local_diagnostics: LocalDiagnostics {
                interrupt: Some(interrupt),
                problem_state_entry: entry,
                ..LocalDiagnostics::empty()
            },
            ..ExecutionStepResult::yielded(YieldReason::InterruptBoundary, InstructionCost::new(1))
        };
        let call = KernelSystemCall { number, pc, step };
        log.take_step(0, &unit, &result, Some(call), step, &memory);
    };
    step(1, 100, MSR_SF | MSR_PR, None);
    step(2, 101, MSR_SF, None);
    let entry = ProblemStateEntry {
        pc: sc_of(100) + 4,
        r1: A.r1,
        r3: 7,
        r13: A.r13,
        vsid: A.vsid,
    };
    step(3, 102, MSR_SF | MSR_PR, Some(Box::new(entry)));
    log.finish(3);
    assert_eq!(
        said(&sink),
        [Said::Return(100, 7, 1, 3, 0), Said::Open(102, 3, NOT_SEEN),]
    );
}

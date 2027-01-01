//! The call records of a step, against the trace of the same run.

use cellgov_effects::Effect;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, SaveRestore,
    UnitStatus, YieldReason,
};
use cellgov_mem::{ByteRange, GuestAddr, PageSize, Region, RegionAccess};
use cellgov_ps3_abi::lv1::call::GET_LOGICAL_PARTITION_ID;
use cellgov_ps3_abi::lv2::syscall::{PROCESS_GETPID, TIMER_CREATE, TIMER_USLEEP, TTY_READ};
use cellgov_time::{Budget, InstructionCost};
use cellgov_trace::TraceReader;

use super::*;
use crate::runtime::StepError;
use crate::LowestClockScheduler;

/// The address of the first `sc`. Call `n` of a script is at `PC + 4 * n`.
const PC: u64 = 0x100;

/// A call: the LEV of the `sc`, r11, and r3.
type Call = (u8, u64, u64);

/// A unit that makes one call in each step.
#[derive(Clone)]
struct Caller {
    id: UnitId,
    script: Vec<Call>,
    at: usize,
    /// An address that each step reads.
    reads: Option<u64>,
}

impl ExecutionUnit for Caller {
    type Snapshot = ();
    fn unit_id(&self) -> UnitId {
        self.id
    }
    fn status(&self) -> UnitStatus {
        if self.at == self.script.len() {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }
    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        Some(SaveRestore { srr0: 0, srr1: 0 })
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        if let Some(addr) = self.reads {
            let range = ByteRange::new(GuestAddr::new(addr), 4).unwrap();
            assert_eq!(ctx.memory().read(range).as_deref(), Some(&[0; 4][..]));
        }
        let (lev, number, r3) = self.script[self.at];
        let pc = PC + 4 * self.at as u64;
        self.at += 1;
        ExecutionStepResult {
            yield_reason: YieldReason::Syscall,
            consumed_cost: InstructionCost::new(1),
            local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(pc, 0, lev),
            fault: None,
            syscall_args: Some([number, r3, 0, 0, 0, 0, 0, 0, 0]),
        }
    }
    fn snapshot(&self) {}
}

fn runtime_over(mem: GuestMemory, script: Vec<Call>, reads: Option<u64>) -> Runtime {
    let mut rt = Runtime::new(mem, Budget::new(4), 100);
    rt.set_mode(RuntimeMode::FullTrace);
    rt.register_unit_with(|id| Caller {
        id,
        script,
        at: 0,
        reads,
    });
    rt
}

fn runtime(script: Vec<Call>) -> Runtime {
    runtime_over(GuestMemory::new(0x1000), script, None)
}

/// Runs `rt` until it stops, and returns the events of each step.
fn run(rt: &mut Runtime) -> (Vec<Vec<CallEvent>>, StepError) {
    let mut steps = Vec::new();
    for _ in 0..100 {
        match rt.step() {
            Ok(mut step) => {
                rt.commit_step(&mut step).expect("the batch commits");
                steps.push(rt.observations().calls.clone());
            }
            Err(stop) => {
                steps.push(rt.observations().calls.clone());
                return (steps, stop);
            }
        }
    }
    panic!("the script does not end");
}

/// The calls of the trace, each with its arguments.
fn traced(rt: &Runtime) -> Vec<(CallNumber, [u64; 8])> {
    TraceReader::new(rt.trace().bytes())
        .filter_map(|record| match record.expect("decode") {
            TraceRecord::SyscallEntered { num, args, .. } => Some((CallNumber::System(num), args)),
            TraceRecord::HypercallEntered { number, args, .. } => {
                Some((CallNumber::Hypercall(number), args))
            }
            _ => None,
        })
        .collect()
}

fn made(steps: &[Vec<CallEvent>]) -> Vec<CallRecord> {
    let events = steps.iter().flatten();
    events
        .filter_map(|event| match event {
            CallEvent::Made(call) => Some(*call),
            _ => None,
        })
        .collect()
}

/// A number that no arm of CellGov's LV2 answers.
const UNKNOWN: u64 = 900;

#[test]
fn the_records_hold_the_calls_of_the_trace_in_its_order() {
    let script = vec![
        (0, PROCESS_GETPID, 0),
        (1, GET_LOGICAL_PARTITION_ID, 0),
        (0, TIMER_USLEEP, 50),
        (0, UNKNOWN, 7),
        // lv1 has no such number, so the run stops.
        (1, 1024, 9),
    ];
    let mut rt = runtime(script.clone());
    let (steps, stop) = run(&mut rt);
    assert_eq!(stop, StepError::HypercallRefused);

    let calls = made(&steps);
    let recorded: Vec<_> = calls.iter().map(|c| (c.number, c.args)).collect();
    assert_eq!(recorded, traced(&rt));
    assert_eq!(recorded.len(), script.len());
    for (n, call) in (0u64..).zip(&calls) {
        assert_eq!((call.pc, call.step), (Some(PC + 4 * n), n + 1), "{call:?}");
    }
    let results: Vec<_> = calls.iter().map(|c| c.result).collect();
    let enosys = u64::from(cellgov_ps3_abi::lv2::errno::CELL_ENOSYS);
    let pid = u64::from(cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID);
    assert_eq!(results, [Some(pid), Some(0), None, Some(enosys), None]);

    // The other modes trace less, and record the same.
    for mode in [RuntimeMode::DeterminismCheck, RuntimeMode::FaultDriven] {
        let mut rt = runtime(script.clone());
        rt.set_mode(mode);
        assert_eq!(run(&mut rt), (steps.clone(), stop), "{mode:?}");
    }
}

#[test]
fn a_hypercall_that_waited_has_the_step_of_its_caller() {
    let mut rt = runtime(vec![(1, GET_LOGICAL_PARTITION_ID, 0)]);
    // The clock of this unit is before the hypercall until the unit steps.
    rt.register_unit_with(|id| Caller {
        id,
        script: vec![(0, PROCESS_GETPID, 0)],
        at: 0,
        reads: None,
    });
    let (steps, _) = run(&mut rt);
    let lengths: Vec<_> = steps.iter().map(Vec::len).collect();
    assert_eq!(lengths, [0, 2, 0], "{steps:?}");
    let calls: Vec<_> = made(&steps)
        .iter()
        .map(|call| (call.number, call.step, call.result.is_some()))
        .collect();
    let hypercall = CallNumber::Hypercall(GET_LOGICAL_PARTITION_ID);
    let system_call = CallNumber::System(PROCESS_GETPID);
    assert_eq!(calls, [(hypercall, 1, true), (system_call, 2, true)]);
}

#[test]
fn a_record_has_the_outcome_that_the_answering_site_gives() {
    let script = vec![
        (0, PROCESS_GETPID, 0),
        // The trace gives this call the `Unsupported` label.
        (0, TTY_READ, 0),
        (0, TIMER_USLEEP, 0),
        (0, TIMER_CREATE, 0x200),
        (0, UNKNOWN, 0),
        (1, GET_LOGICAL_PARTITION_ID, 0),
        (1, 1024, 0),
    ];
    let mut rt = runtime(script);
    let (steps, _) = run(&mut rt);
    let outcomes: Vec<_> = made(&steps)
        .iter()
        .map(|call| match call.outcome {
            Outcome::Handled => "handled",
            Outcome::Stubbed(_) => "stubbed",
            Outcome::Missing(_) => "missing",
        })
        .collect();
    assert_eq!(
        outcomes,
        ["handled", "handled", "handled", "stubbed", "missing", "stubbed", "missing"]
    );
}

#[test]
fn a_blocked_call_returns_in_a_later_step() {
    let mut rt = runtime(vec![(0, TIMER_USLEEP, 50), (0, PROCESS_GETPID, 0)]);
    let (steps, _) = run(&mut rt);
    let [CallEvent::Made(sleep)] = steps[0][..] else {
        panic!("{steps:?}");
    };
    assert_eq!(sleep.result, None);
    let returned = CallEvent::Returned(CallReturn {
        number: CallNumber::System(TIMER_USLEEP),
        unit: UnitId::new(0),
        pc: Some(PC),
        made_at: 1,
        result: 0,
    });
    assert_eq!(steps[1][0], returned);
    assert_eq!(steps[1].len(), 2);
    // Only a call that did not return waits for its return.
    assert!(rt.calls.open.is_empty(), "{:?}", rt.calls.open);
}

#[test]
fn only_the_first_call_of_a_site_with_a_gap_is_the_first() {
    /// One `sc` that makes the same call twice, and another `sc`.
    #[derive(Clone)]
    struct Loop(Caller);
    impl ExecutionUnit for Loop {
        type Snapshot = ();
        fn unit_id(&self) -> UnitId {
            self.0.id
        }
        fn status(&self) -> UnitStatus {
            self.0.status()
        }
        fn run_until_yield(
            &mut self,
            budget: Budget,
            ctx: &ExecutionContext<'_>,
            effects: &mut Vec<Effect>,
        ) -> ExecutionStepResult {
            let mut result = self.0.run_until_yield(budget, ctx, effects);
            let pc = if self.0.at <= 2 { PC } else { PC + 4 };
            result.local_diagnostics.pc = Some(pc);
            result
        }
        fn snapshot(&self) {}
    }
    let mut rt = Runtime::new(GuestMemory::new(0x1000), Budget::new(4), 100);
    rt.register_unit_with(|id| {
        Loop(Caller {
            id,
            script: vec![(0, UNKNOWN, 0); 3],
            at: 0,
            reads: None,
        })
    });
    let (steps, _) = run(&mut rt);
    let first: Vec<_> = made(&steps).iter().map(|call| call.first_at_site).collect();
    assert_eq!(first, [true, false, true]);
    let sites: Vec<_> = rt
        .gap_sites()
        .map(|(site, count)| (site.number, site.pc, count))
        .collect();
    let number = Some(CallNumber::System(UNKNOWN));
    assert_eq!(sites, [(number, Some(PC), 2), (number, Some(PC + 4), 1)]);
}

#[test]
fn a_read_of_a_reserved_region_names_the_missing_part_in_each_mode() {
    let reserved = RegionAccess::ReservedZeroReadable;
    let regions = || {
        vec![
            Region::new(0, 0x1000, "main", PageSize::Page4K),
            Region::with_access(0x1_0000, 0x1_0000, "rsx", PageSize::Page64K, reserved),
            Region::with_access(
                0x2_0000,
                0x1_0000,
                "spu_reserved",
                PageSize::Page64K,
                reserved,
            ),
        ]
    };
    for mode in [
        RuntimeMode::FullTrace,
        RuntimeMode::DeterminismCheck,
        RuntimeMode::FaultDriven,
    ] {
        for (addr, system) in [(0x1_0000, System::Gpu), (0x2_0000, System::Spu)] {
            let mem = GuestMemory::from_regions(regions()).unwrap();
            let script = vec![(0, PROCESS_GETPID, 0); 2];
            let mut rt = runtime_over(mem, script, Some(addr));
            rt.set_mode(mode);
            let (steps, _) = run(&mut rt);
            let reads: Vec<_> = steps
                .iter()
                .flatten()
                .filter_map(|event| match event {
                    CallEvent::ReservedRead(read) => {
                        Some((read.step, read.read.addr, read.gap.system, read.first))
                    }
                    _ => None,
                })
                .collect();
            let expected = [(1, addr, system, true), (2, addr, system, false)];
            assert_eq!(reads, expected, "{mode:?}");
            let counts: Vec<_> = rt.gap_sites().map(|(_, count)| count).collect();
            assert_eq!(counts, [2], "{mode:?}");
        }
    }
}

#[test]
fn a_read_for_the_outcome_of_a_call_is_no_read_of_the_guest() {
    const RESERVED: u32 = 0x1_0000;
    let reserved = RegionAccess::ReservedZeroReadable;
    let regions = vec![
        Region::new(0, 0x1000, "main", PageSize::Page4K),
        Region::with_access(
            RESERVED.into(),
            0x1_0000,
            "rsx",
            PageSize::Page64K,
            reserved,
        ),
    ];
    let mem = GuestMemory::from_regions(regions).unwrap();
    let mut rt = runtime_over(mem, Vec::new(), None);
    let create = cellgov_lv2::Lv2Request::EventQueueCreate {
        id_ptr: 0x100,
        attr_ptr: RESERVED,
        key: 0,
        size: 4,
    };
    rt.dispatch_lv2_request(create, UnitId::new(0));
    let result = rt.registry_mut().drain_syscall_return(UnitId::new(0));
    assert_eq!(result, Some(0));
    assert_eq!(rt.memory().provisional_read_count(), 0);
}

#[test]
fn a_restore_forgets_the_calls_of_the_run_that_it_leaves() {
    let mut rt = runtime(vec![
        (0, UNKNOWN, 0),
        (0, TIMER_USLEEP, 50),
        (0, PROCESS_GETPID, 0),
    ]);
    for _ in 0..2 {
        let mut step = rt.step().expect("a unit runs");
        rt.commit_step(&mut step).expect("the batch commits");
    }
    assert_eq!(rt.gap_sites().count(), 1);
    assert_eq!(rt.observations().calls.len(), 1);
    let asleep = rt.snapshot();
    rt.restore_into(&asleep);
    assert_eq!(rt.gap_sites().count(), 0);
    assert_eq!(rt.observations().calls, []);

    // The sleep returns to the unit, with no event.
    rt.set_scheduler(LowestClockScheduler::new());
    let events = run(&mut rt).0.concat();
    let [CallEvent::Made(call)] = events[..] else {
        panic!("{events:?}");
    };
    assert_eq!(call.number, CallNumber::System(PROCESS_GETPID));
}

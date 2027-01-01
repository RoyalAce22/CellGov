//! The history of a title's run at each way that the run can end, and past an
//! error that does not end it.

use std::rc::Rc;

use cellgov_compare::BootOutcome;
use cellgov_core::Runtime;
use cellgov_diag::{Level, Place};
use cellgov_event::UnitId;
use cellgov_log::RECENT_CALLS;
use cellgov_lv2::{GroupState, PpuThreadAttrs};
use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, RegisterChange,
    RegisterStore, RegisterWord, StagedWrite, StagingMemory,
};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::lv2::syscall::{
    PPU_THREAD_EXIT, PROCESS_EXIT, PROCESS_GETPID, SEMAPHORE_WAIT, TIMER_CREATE,
};
use cellgov_spu::SpuExecutionUnit;
use cellgov_testkit::world::{CountingUnit, DmaSubmitter, WritingUnit};
use cellgov_time::Budget;

use super::{last_tty_write_tests, refused_gpu_command_tests};
use crate::step_loop::run_support::{run_to_end, Log};
use crate::step_loop::RunEnd;
use crate::{ChildInitPlans, Stream};

const MEMORY: usize = 0x1_0000;
/// A PPU word that no instruction has.
const ILLEGAL: u32 = 0;
/// `sc` with LEV 1.
const HYPERCALL: u32 = 0x4400_0022;
/// `b .`.
const SPIN: u32 = 0x4800_0000;

/// `li r3, first`, `li r4, 0`, `li r11, number` and `sc`.
fn call(number: u64, first: u32) -> [u32; 4] {
    let number = u32::try_from(number).expect("a small number");
    [
        0x3860_0000 | first,
        0x3880_0000,
        0x3960_0000 | number,
        0x4400_0002,
    ]
}

fn range(at: u64, length: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(at), length).expect("a range")
}

/// A memory that holds `code` at address 0.
fn memory(code: &[u32]) -> GuestMemory {
    let mut mem = GuestMemory::new(MEMORY);
    let bytes: Vec<u8> = code.iter().flat_map(|word| word.to_be_bytes()).collect();
    mem.apply_commit(range(0, bytes.len() as u64), &bytes)
        .expect("mapped");
    mem
}

/// A runtime whose unit 0 calls `sys_process_getpid` and then runs `after`.
fn after_getpid(after: &[u32], budget: u64, max_steps: usize) -> Runtime {
    let code = [&call(PROCESS_GETPID, 0), after].concat();
    let mut rt = Runtime::new(memory(&code), Budget::new(budget), max_steps);
    rt.register_unit_with(PpuExecutionUnit::new);
    rt
}

/// The register word that [`unsettled`] stores to.
const WORD: u64 = 0x240_0381_0010;
const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x4000,
    length: 0x1000,
};

/// A rule that takes each store.
fn take(words: &mut [RegisterWord], _: usize, store: RegisterStore, _: DmaView<'_>) -> bool {
    words[0] = RegisterWord::known(store.value);
    true
}

/// An expiry that settles no change of the window.
fn settle_none(_: &mut [RegisterWord], _: &RegisterChange<'_>) -> bool {
    false
}

/// A runtime whose unit 0 calls `sys_process_getpid`, and whose unit 1 sends a
/// DMA transfer into a window that a register file refuses to settle.
fn unsettled() -> Runtime {
    let mut mem = memory(&[&call(PROCESS_GETPID, 0)[..], &[SPIN]].concat());
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .expect("a window");
    mem.declare_unmodelled(WORD & !0xFFFF, 0x1_0000)
        .expect("a span");
    let words = [(WORD, RegisterWord::UNKNOWN)];
    mem.declare_registers_with_record(&words, 0, take, Some(settle_none))
        .expect("a register file");
    let mut store = StagingMemory::new();
    store.stage(StagedWrite::new(range(WORD, 4), &[0, 0, 0, 1]));
    store.drain_into(&mut mem).expect("the store lands");
    let mut rt = Runtime::new(mem, Budget::new(100), 100_000);
    rt.register_unit_with(PpuExecutionUnit::new);
    rt.register_unit_with(|id| {
        let (from, to) = (range(0x2000, 4), range(WINDOW.real, 4));
        DmaSubmitter::new(id, from, to, vec![1; 4])
    });
    rt
}

/// A runtime whose unit 0 calls `sys_process_getpid` and exits its thread, and
/// whose unit 1 spends its whole budget, which leaves time for no second one.
fn overflow() -> Runtime {
    let mut rt = after_getpid(&call(PPU_THREAD_EXIT, 0), u64::MAX - 5, 1_000);
    rt.register_unit_with(|id| CountingUnit::new(id, 9));
    rt
}

/// A runtime whose unit 1 stores past the end of memory.
fn refused_store() -> Runtime {
    let mut rt = after_getpid(&[SPIN], 100, 1_000);
    rt.register_unit_with(|id| WritingUnit::new(id, 5, range(MEMORY as u64, 4)));
    rt
}

/// A runtime whose unit 1 is a running SPU thread that makes `stop 0x3`, which
/// CellGov's LV2 does not serve.
fn unserved_stop() -> Runtime {
    let mut rt = after_getpid(&[SPIN], 100, 1_000);
    let spu = rt.register_unit_with(|id| {
        let mut spu = SpuExecutionUnit::new(id);
        spu.state_mut().ls[..4].copy_from_slice(&[0, 0, 0, 3]);
        spu
    });
    let groups = rt.lv2_host_mut().thread_groups_mut();
    let group = groups.create(1).expect("a group");
    groups.get_mut(group).expect("the group").state = GroupState::Running;
    groups
        .record_spu(spu, group, 0)
        .expect("the SPU joins the group");
    rt
}

/// The id of the semaphore that a thread of [`hang`] waits for.
const SEMAPHORE: u32 = 7;
/// How many calls the other thread of [`hang`] makes after the wait.
const LATER_CALLS: usize = RECENT_CALLS + 10;

/// A runtime whose unit 0 blocks in its first call for good. Unit 1 then makes
/// [`LATER_CALLS`] calls and also blocks.
fn hang() -> Runtime {
    let wait = call(SEMAPHORE_WAIT, SEMAPHORE);
    let mut code = wait.to_vec();
    let entry = 4 * code.len() as u64;
    code.extend(call(PROCESS_GETPID, 0).repeat(LATER_CALLS));
    code.extend(wait);
    let mut rt = Runtime::new(memory(&code), Budget::new(100), 1_000);
    for pc in [0, entry] {
        let unit = rt.register_unit_with(|id| {
            let mut unit = PpuExecutionUnit::new(id);
            unit.state_mut().pc = pc;
            unit
        });
        let thread = PpuThreadAttrs {
            entry: pc,
            arg: 0,
            stack_base: 0,
            stack_size: 0,
            priority: 1000,
            tls_base: 0,
        };
        if unit == UnitId::new(0) {
            rt.lv2_host_mut().seed_primary_ppu_thread(unit, thread);
        } else {
            let threads = rt.lv2_host_mut().ppu_threads_mut();
            threads.create(unit, thread).expect("a thread");
        }
    }
    rt.lv2_host_mut()
        .semaphores_mut()
        .create_with_id(SEMAPHORE, 0, 8)
        .expect("a semaphore");
    rt
}

fn run(rt: &mut Runtime) -> (RunEnd, Rc<Log>) {
    let log = Rc::default();
    let end = run_to_end(rt, &ChildInitPlans::default(), &log);
    (end, log)
}

#[test]
fn each_way_that_a_run_ends_leaves_its_last_calls_and_pcs_in_the_history() {
    use BootOutcome::{Fault, MaxSteps, ProcessExit, TimeOverflow};
    const GETPID: &str = "  lv2: sys_process_getpid (1) returned 0x1000500: ";
    let rows = [
        (
            "guest_fault",
            after_getpid(&[ILLEGAL], 100, 1_000),
            Fault,
            GETPID,
        ),
        ("commit_refused", refused_store(), Fault, GETPID),
        ("step_cap", after_getpid(&[SPIN], 100, 3), MaxSteps, GETPID),
        ("time_overflow", overflow(), TimeOverflow, GETPID),
        ("host_write_unsettled", unsettled(), Fault, GETPID),
        ("spu_thread_error", unserved_stop(), Fault, GETPID),
        (
            "hypercall_refused",
            after_getpid(&[HYPERCALL], 100, 1_000),
            Fault,
            // The commit before the refused step has this call.
            "  lv1: write_htab_entry (1) did not return: ",
        ),
        (
            "process_exit",
            after_getpid(&call(PROCESS_EXIT, 0), 100, 1_000),
            ProcessExit,
            "  lv2: sys_process_exit (22) did not return: ",
        ),
        (
            "units_finished",
            {
                let mut rt = Runtime::new(memory(&[]), Budget::new(1), 9);
                rt.register_unit_with(|id| CountingUnit::new(id, 1));
                rt
            },
            Fault,
            "recent calls: none",
        ),
        (
            "gpu_command_refused",
            refused_gpu_command_tests::runtime(),
            Fault,
            "recent calls: none",
        ),
        (
            "mfc_exception",
            last_tty_write_tests::runtime(),
            Fault,
            "  lv2: sys_tty_write (403) returned CELL_OK (0x0): ",
        ),
    ];
    for (name, mut rt, outcome, line) in rows {
        let (end, log) = run(&mut rt);
        assert_eq!((end.event.name, end.outcome), (name, outcome), "{end:?}");
        assert_eq!(end.at.step, rt.steps_taken() as u64, "{name}");
        if name == "hypercall_refused" {
            // The `sc` after the four instructions of the first call.
            let refused = Place::of_unit(end.at.step, UnitId::new(0), Some(0x10));
            assert_eq!(end.at, refused, "{name}");
            let report = cellgov_log::message(&end.event);
            let case = report.lines().last();
            let call = "  write_htab_entry (1) from problem state of UnitId(0) at pc 0x";
            assert_eq!(case, Some(format!("{call}{:016x}", 0x10).as_str()));
        }
        let Some(history) = log.recent.text() else {
            assert_eq!(line, "recent calls: none", "{name}");
            continue;
        };
        let mut lines = history.lines();
        assert!(lines.any(|l| l.starts_with(line)), "{name}: {history}");
        assert!(lines.any(|l| l == "recent pcs:"), "{name}: {history}");
    }
}

#[test]
fn a_hang_lists_an_open_call_that_is_older_than_the_whole_history() {
    let (end, log) = run(&mut hang());
    assert_eq!((end.event.name, end.outcome), ("hang", BootOutcome::Fault));
    let history = log.history();
    let (ended, open) = history
        .split_once("\nno return seen:\n")
        .expect("open calls");
    assert_eq!(ended.lines().count(), 1 + RECENT_CALLS, "{history}");
    assert!(!ended.contains("sys_semaphore_wait"), "{history}");
    let open: Vec<&str> = open.lines().take(2).collect();
    let start = "  lv2: sys_semaphore_wait (92): args 0x7 0x0 ";
    assert!(open.iter().all(|line| line.starts_with(start)), "{open:?}");
    assert!(open[0].ends_with(", pc 0xc, unit 0, step 1"), "{open:?}");
    let last = format!("unit 1, step {}", LATER_CALLS + 2);
    assert!(open[1].ends_with(&last), "{open:?}");
}

#[test]
fn a_run_goes_on_after_an_error_and_its_history_has_the_calls_from_before_and_after() {
    /// A number that CellGov's LV2 does not know.
    const UNKNOWN: u64 = 900;
    let after = [
        call(UNKNOWN, 0),
        call(TIMER_CREATE, 0x800),
        call(PROCESS_EXIT, 0),
    ];
    let (end, log) = run(&mut after_getpid(&after.concat(), 100, 1_000));
    assert_eq!(end.outcome, BootOutcome::ProcessExit);
    let records = log.records.borrow();
    let errors: Vec<_> = records
        .iter()
        .filter(|(_, record)| matches!(record.level, Level::Error | Level::Fatal))
        .map(|(stream, record)| (*stream, record.level, record.event.name))
        .collect();
    assert_eq!(errors, [(Stream::Warnings, Level::Error, "call_with_gap")]);
    let history = log.history();
    let names: Vec<&str> = history
        .lines()
        .filter_map(|line| line.strip_prefix("  lv2: ")?.split(" (").next())
        .map(|name| name.split(" returned").next().unwrap_or(name))
        .collect();
    assert_eq!(
        names,
        [
            "sys_process_getpid",
            "system call 900",
            "sys_timer_create",
            "sys_process_exit",
        ],
        "{history}"
    );
}

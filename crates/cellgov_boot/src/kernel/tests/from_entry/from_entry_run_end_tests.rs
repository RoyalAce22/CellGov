//! The history, the stages and the console text of a kernel run that stops.

use std::rc::Rc;

use cellgov_core::{CallEvent, CallNumber, Runtime};
use cellgov_log::RECENT_CALLS;
use cellgov_ppu::supervisor::SupervisorState;
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_interrupt::{VECTOR_SYSTEM_CALL, VECTOR_SYSTEM_RESET_THREAD1};
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_SF;
use cellgov_ps3_abi::lv1::call::{LOGICAL_CONSOLE_SEND, PAUSE};

use super::page_table::{hypercall, li, mr, oris, send_r8, DATA_RA_HIGH, ESID_EA, STOP_CALL};
use super::system_call::{enter_program, map_program, place, FAR_DECREMENTER, PROGRAM, SC_0};
use super::*;
use crate::kernel::from_entry::{
    kernel_partition, run_started_kernel_to, start_kernel, RunOutput, Threads,
};
use crate::kernel::{run_kernel_narrated, KernelRun, KernelServices};
use crate::step_loop::run_support::{run_to_end, Log};
use crate::ChildInitPlans;

const FW_KERNEL: &str = "4.93";

/// Where hardware thread 1 runs its own code.
const THREAD_1: u64 = 0x2000;

const RFID: u32 = 0x4C00_0024;

fn narrated(elf: &[u8], max_steps: usize) -> (KernelRun, Log) {
    let log = Log::default();
    let services = KernelServices::default();
    let run = run_kernel_narrated(elf, FW_KERNEL, max_steps, &services, &log).expect("a run");
    (run, log)
}

/// A kernel in which hardware thread 0 runs `code` and hardware thread 1 runs
/// `other`.
fn two_threads(mut code: Vec<u32>, other: &[u32]) -> Vec<u8> {
    place(&mut code, THREAD_1, other);
    from_both_vectors(code)
}

/// A kernel in which hardware thread 0 runs `code` from its start, and hardware
/// thread 1 from [`THREAD_1`].
fn from_both_vectors(code: Vec<u32>) -> Vec<u8> {
    let mut words = vec![0x4800_0000 | (THREAD_1 - VECTOR_SYSTEM_RESET_THREAD1) as u32];
    words.extend(code);
    elf_image(BASE, 0, &words, 0x104)
}

/// `li r3, 1` and the pause hypercall. No wake ends the pause.
pub(super) fn pause() -> Vec<u32> {
    let mut code = vec![li(3, 1)];
    code.extend(hypercall(PAUSE));
    code
}

/// `code` after `count` instructions that change only r9.
pub(super) fn after_nops(count: usize, code: &[u32]) -> Vec<u32> {
    let mut all = vec![li(9, 0); count];
    all.extend(code);
    all
}

/// Adds a PPU unit to `rt` that runs in the kernel's partition from the real
/// address `pc`.
pub(super) fn add_ppu_unit(rt: &mut Runtime, pc: u64) {
    rt.register_unit_with(|id| {
        let mut unit = PpuExecutionUnit::new(id);
        let mut supervisor = SupervisorState::new(MSR_SF);
        supervisor.partition = kernel_partition(FW_KERNEL).expect("a partition");
        unit.state_mut().set_supervisor(Some(supervisor));
        unit.state_mut().pc = pc;
        unit
    });
}

#[test]
fn each_stop_leaves_the_last_calls_and_pcs_of_the_kernel_in_the_history() {
    let after_send = |code: &[u32]| {
        let mut all = send_r8();
        all.extend(code);
        kernel_elf(&all)
    };
    let stop_call = hypercall(STOP_CALL);
    // The console send.
    const SEND: &str = "  lv1: undocumented_function_107 (107) returned 0x0: ";
    type IsStop = fn(&KernelRunStop) -> bool;
    let rows: [(&str, Vec<u8>, IsStop, &str); 4] = [
        (
            "a refused hypercall",
            after_send(&stop_call),
            |stop| matches!(stop, KernelRunStop::Refused(_)),
            // The step that the runtime refuses has this call.
            "  lv1: hypercall 124 did not return: ",
        ),
        (
            "a fault",
            after_send(&[MFSPR_R0_PVR]),
            |stop| matches!(stop, KernelRunStop::Fault { .. }),
            SEND,
        ),
        (
            "the step cap",
            after_send(&[B_SELF]),
            |stop| *stop == KernelRunStop::StepCap,
            SEND,
        ),
        (
            "a pause of each thread",
            {
                let mut code = send_r8();
                code.extend(pause());
                two_threads(code, &pause())
            },
            |stop| matches!(stop, KernelRunStop::NoWake { .. }),
            "  lv1: pause (",
        ),
    ];
    for (name, elf, is_stop, line) in rows {
        let (run, log) = narrated(&elf, 50);
        assert!(is_stop(&run.stop), "{name}: {:?}", run.stop);
        let history = log.history();
        let mut lines = history.lines();
        assert!(lines.any(|l| l.starts_with(line)), "{name}: {history}");
        assert!(lines.any(|l| l == "recent pcs:"), "{name}: {history}");
        assert!(
            lines.any(|l| l.starts_with("  thread 0: 0x")),
            "{name}: {history}"
        );
        assert_eq!(run, run_kernel_from_entry(&elf, FW_KERNEL, 50).unwrap());
    }
}

/// The system call from which its thread never returns.
const BLOCKED: u32 = 141;
/// The system call that the kernel answers.
const ANSWERED: u32 = 143;
/// The system call at which the kernel pauses the hardware thread.
const LAST: u32 = 142;
const LATER_CALLS: u32 = RECENT_CALLS as u32 + 10;

/// A kernel whose first program thread makes [`BLOCKED`]. The kernel then
/// enters a second one, which makes [`LATER_CALLS`] calls and [`LAST`].
fn hang() -> Vec<u8> {
    let stack = |low: u32, thread: u32| [li(1, low), oris(1, 1, ESID_EA), li(13, thread)];
    // `cmpwi r11, number` and `bne` past `words` words.
    let unless = |number: u32, words: usize| {
        let skip = 4 * (words as u32 + 1);
        [0x2C0B_0000 | number, 0x4082_0000 | skip]
    };
    let mut code = map_program();
    code.extend(FAR_DECREMENTER);
    code.extend(stack(0x1800, 0x1234));
    code.extend(enter_program());

    let second = PROGRAM as u32 & 0xFFFF | 8;
    let mut switch = stack(0x1C00, 0x5678).to_vec();
    // `mtsrr0 r3` and `rfid`.
    switch.extend([li(3, second), oris(3, 3, ESID_EA), 0x7C7A_03A6, RFID]);
    let mut handler = unless(BLOCKED, switch.len()).to_vec();
    handler.extend(switch);
    handler.extend(unless(LAST, pause().len()));
    handler.extend(pause());
    handler.extend([li(3, 0), RFID]);
    place(&mut code, VECTOR_SYSTEM_CALL, &handler);
    place(&mut code, THREAD_1, &pause());

    let program = [
        li(11, BLOCKED),
        SC_0,
        li(14, LATER_CALLS),
        li(11, ANSWERED),
        SC_0,
        // `addi r14, r14, -1`, `cmpwi r14, 0` and `bne` to the `li r11`.
        0x39CE_FFFF,
        0x2C0E_0000,
        0x4082_FFF0,
        li(11, LAST),
        SC_0,
    ];
    place(&mut code, u64::from(DATA_RA_HIGH) << 16, &program);
    from_both_vectors(code)
}

#[test]
fn a_hang_lists_an_open_call_that_is_older_than_the_whole_history() {
    let (run, log) = narrated(&hang(), 10_000);
    let history = log.history();
    assert!(
        matches!(run.stop, KernelRunStop::NoWake { .. }),
        "{:?}: {history}",
        run.stop
    );
    let (ended, open) = history
        .split_once("\nno return seen:\n")
        .expect("open calls");
    assert_eq!(ended.lines().count(), 1 + RECENT_CALLS, "{history}");
    let number = |number| cellgov_log::SystemCall(u64::from(number)).to_string();
    assert!(!ended.contains(&number(BLOCKED)), "{history}");
    let (open, _) = open.split_once("\nrecent pcs:").expect("the PCs");
    let open: Vec<&str> = open.lines().collect();
    for (line, call) in open.iter().zip([BLOCKED, LAST]) {
        let start = format!("  lv2: {}: args ", number(call));
        assert!(line.starts_with(&start), "{open:?}");
    }
    let blocked = format!(", pc 0x{:x}, thread 0, step ", PROGRAM + 4);
    assert!(open[0].contains(&blocked), "{open:?}");
    // A pause that no step answers is no open call.
    assert_eq!(open.len(), 2, "{open:?}");
}

#[test]
fn the_kernel_and_its_first_process_have_one_stage_record_each_in_order() {
    let (run, log) = narrated(&hang(), 10_000);
    let first = run.progress.first_process.expect("a first process");
    assert_eq!(
        log.texts("stage"),
        [
            format!("stage: kernel at 0x{ENTRY:x}"),
            format!("stage: first process at 0x{:x}", first.entry),
        ]
    );
}

/// A runtime whose last step answers a console send and refuses the run.
///
/// Hardware thread 1 and the last unit pause first. The last unit has the last
/// step before the refusal, and its commit answers the pause of hardware thread
/// 0. The send and the refused call have one later tick, so the next step
/// answers both of them.
fn send_and_refusal_in_one_step() -> (Runtime, Threads) {
    let call = |number| {
        let mut code = vec![li(8, 1), mr(5, 8), li(3, 0), li(4, 8)];
        code.extend(hypercall(number));
        code.push(B_SELF);
        code
    };
    let units = [
        (0x2400, after_nops(120, &call(LOGICAL_CONSOLE_SEND))),
        (0x2800, after_nops(120, &call(STOP_CALL))),
        (0x2C00, after_nops(20, &pause())),
    ];
    let mut code = after_nops(60, &pause());
    place(&mut code, THREAD_1, &pause());
    for (at, unit) in &units {
        place(&mut code, *at, unit);
    }
    let elf = from_both_vectors(code);
    let (mut rt, threads) = start_kernel(&elf, FW_KERNEL, 100).expect("a start");
    for (at, _) in units {
        add_ppu_unit(&mut rt, at);
    }
    (rt, threads)
}

#[test]
fn a_console_send_that_waits_until_the_step_of_a_refusal_gives_its_text() {
    let (mut rt, threads) = send_and_refusal_in_one_step();
    let log = Log::default();
    let watch = &mut |_: &Runtime, _| {};
    let output = RunOutput::new(&log, FW_KERNEL, watch);
    let run = run_started_kernel_to(&mut rt, FW_KERNEL, threads, output);
    assert!(
        matches!(run.stop, KernelRunStop::Refused(_)),
        "{:?}",
        run.stop
    );
    let calls = &rt.observations().calls;
    assert_eq!(calls.len(), 2, "the refused step answers both: {calls:?}");
    let send = CallNumber::Hypercall(LOGICAL_CONSOLE_SEND);
    assert!(
        calls
            .iter()
            .any(|event| matches!(event, CallEvent::Made(call) if call.number == send)),
        "{calls:?}"
    );
    assert_eq!(run.console, 1u64.to_be_bytes());
    assert_eq!(*log.text.borrow(), run.console);
}

#[test]
fn the_step_loop_of_a_title_logs_the_calls_that_a_refused_step_answers() {
    let (mut rt, _) = send_and_refusal_in_one_step();
    let log = Rc::default();
    let end = run_to_end(&mut rt, &ChildInitPlans::default(), &log);
    assert_eq!(end.event.name, "hypercall_refused");
    assert_eq!(rt.observations().calls.len(), 2);
    let history = log.history();
    let calls = [
        "  lv1: undocumented_function_107 (107) returned 0x0: ",
        "  lv1: hypercall 124 did not return: ",
    ];
    for call in calls {
        assert!(
            history.lines().any(|line| line.starts_with(call)),
            "{history}"
        );
    }
}

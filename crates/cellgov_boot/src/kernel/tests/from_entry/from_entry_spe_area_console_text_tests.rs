//! The console text of a run that a refused access to the area stops.

use cellgov_core::{CallEvent, CallNumber};
use cellgov_ps3_abi::hw::ppu_interrupt::VECTOR_SYSTEM_RESET_THREAD1;
use cellgov_ps3_abi::lv1::call::LOGICAL_CONSOLE_SEND;

use super::super::run_end::{add_ppu_unit, after_nops, pause};
use super::*;
use crate::kernel::from_entry::{run_started_kernel_to, RunOutput};
use crate::step_loop::run_support::Log;

/// Where hardware thread 1 and the two added units run their own code.
const OTHERS: [u64; 3] = [0x8000, 0x9000, 0xA000];

#[test]
fn a_console_send_that_waits_until_the_step_of_a_refused_access_gives_its_text() {
    let mut program = Program::new();
    program.push([li(3, vas_id())]);
    program.push(hypercall(SELECT_VIRTUAL_ADDRESS_SPACE));
    let last_setup_call = program.next() - 4;
    program.push(after_nops(120, &[li(8, 1)]));
    program.push(send_r8());
    program.last(ld(10, LS, 0x200));
    // The second added unit has the last step before the refusal, and its commit
    // answers the pause of the first. The next step answers the send, which has a
    // later tick, and then runs hardware thread 0 up to its access.
    let others = [pause(), after_nops(60, &pause()), after_nops(20, &pause())];
    for (at, code) in OTHERS.iter().zip(others) {
        program.sites.extend((BASE + at..).step_by(4).zip(code));
    }
    let mut elf = program.elf();
    // The ELF header and one program header come before the segment.
    let vector = 64 + 56 + VECTOR_SYSTEM_RESET_THREAD1 as usize;
    let branch = 0x4800_0000 | (OTHERS[0] - VECTOR_SYSTEM_RESET_THREAD1) as u32;
    elf[vector..vector + 4].copy_from_slice(&branch.to_be_bytes());

    let (mut rt, threads) = Program::start_elf(&elf);
    let is_last = |event: &CallEvent| matches!(event, CallEvent::Made(call) if call.pc == Some(last_setup_call));
    for _ in 0..100 {
        let mut step = rt.step().expect("a step of the setup");
        rt.commit_step(&mut step).expect("a commit of the setup");
        if rt.observations().calls.iter().any(is_last) {
            break;
        }
    }
    assert!(rt.observations().calls.iter().any(is_last));
    add_ppu_unit(&mut rt, OTHERS[1]);
    add_ppu_unit(&mut rt, OTHERS[2]);

    let log = Log::default();
    let watch = &mut |_: &Runtime, _| {};
    let output = RunOutput::new(&log, "4.93", watch);
    let run = run_started_kernel_to(&mut rt, "4.93", threads, output);
    assert!(
        matches!(run.stop, KernelRunStop::SpeArea(_)),
        "{:?}",
        run.stop
    );
    let calls = &rt.observations().calls;
    assert_eq!(
        calls.len(),
        1,
        "the refused step answers the send: {calls:?}"
    );
    let send = CallNumber::Hypercall(LOGICAL_CONSOLE_SEND);
    assert!(
        matches!(&calls[..], [CallEvent::Made(call)] if call.number == send),
        "{calls:?}"
    );
    assert_eq!(run.console, 1u64.to_be_bytes());
    assert_eq!(*log.text.borrow(), run.console);
}

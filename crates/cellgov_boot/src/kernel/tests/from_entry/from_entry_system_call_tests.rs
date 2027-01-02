//! The position that a run gives for a thread when its program makes a
//! system call.

use cellgov_ps3_abi::hw::ppu_interrupt::VECTOR_SYSTEM_CALL;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_PR, SLB_VALID};
use cellgov_ps3_abi::lv1::call::{
    CONSTRUCT_VIRTUAL_ADDRESS_SPACE, SELECT_VIRTUAL_ADDRESS_SPACE, STORAGE_READ, WRITE_HTAB_ENTRY,
};

use super::super::{KernelHypercall, KernelSystemCall};
use super::page_table::{
    hypercall, li, lis, ori, oris, vas_id, DATA_PAGE, DATA_RA_HIGH, ESID_EA, PP_READ_WRITE, SLOT,
    STOP_CALL, VSID,
};
use super::*;

/// The effective address of the program.
pub(super) const PROGRAM: u64 = ((ESID_EA << 16) | DATA_PAGE) as u64;
const SYSTEM_CALL: u32 = 141;
pub(super) const SC_0: u32 = 0x4400_0002;

/// Puts the segment of the program in the SLB of the thread.
pub(super) fn map_segment() -> [u32; 5] {
    [
        li(12, 0),
        oris(12, 12, ESID_EA | (SLB_VALID >> 16) as u32),
        lis(13, VSID >> 4),
        ori(13, 13, (VSID & 0xF) << 12),
        // `slbmte r13, r12`.
        0x7C00_0324 | (13 << 21) | (12 << 11),
    ]
}

/// Maps the page of the program.
pub(super) fn map_program() -> Vec<u32> {
    let mut code = vec![li(3, 0), li(4, 2), lis(5, 0x1014), SLDI_R5_32];
    code.extend(hypercall(CONSTRUCT_VIRTUAL_ADDRESS_SPACE));
    code.push(li(3, vas_id()));
    code.extend(hypercall(SELECT_VIRTUAL_ADDRESS_SPACE));
    code.extend(map_segment());
    code.extend([
        li(3, 0),
        li(4, SLOT),
        lis(5, VSID >> 4),
        ori(5, 5, ((VSID & 0xF) << 12) | 1),
        lis(6, DATA_RA_HIGH),
        ori(6, 6, PP_READ_WRITE),
    ]);
    code.extend(hypercall(WRITE_HTAB_ENTRY));
    code
}

/// Enters the program with `rfid`.
pub(super) fn enter_program() -> [u32; 7] {
    [
        // `mtsrr0 r3`, `mfmsr r4`, `mtsrr1 r4` and `rfid`.
        li(3, DATA_PAGE),
        oris(3, 3, ESID_EA),
        0x7C7A_03A6,
        0x7C80_00A6,
        ori(4, 4, MSR_PR as u32),
        0x7C9B_03A6,
        0x4C00_0024,
    ]
}

/// Puts `words` at the real address `real` of the `code` of a [`kernel_elf`],
/// past the words that it has.
pub(super) fn place(code: &mut Vec<u32>, real: u64, words: &[u32]) {
    let at = ((BASE + real - ENTRY) / 4) as usize;
    assert!(code.len() <= at, "{} words before {real:#x}", code.len());
    code.resize(at, B_SELF);
    code.extend(words);
}

/// `mtdec r4` with a value that takes no interrupt during a test.
pub(super) const FAR_DECREMENTER: [u32; 2] = [0x3C80_7FFF, 0x7C96_03A6];

/// A kernel that maps the page of the program and enters it with `rfid`. The
/// program makes a storage hypercall, which lv1 denies to problem state, and
/// then its system call. The system call vector fills r3 to r10 and makes [`STOP_CALL`].
fn program_elf() -> Vec<u8> {
    let mut code = map_program();
    code.extend(FAR_DECREMENTER);
    code.extend(enter_program());
    let mut handler: Vec<u32> = (3..=10).map(|register| li(register, register)).collect();
    handler.extend(hypercall(STOP_CALL));
    place(&mut code, VECTOR_SYSTEM_CALL, &handler);
    let mut program = hypercall(STORAGE_READ).to_vec();
    program.extend([li(11, SYSTEM_CALL), SC_0]);
    place(&mut code, u64::from(DATA_RA_HIGH) << 16, &program);
    kernel_elf(&code)
}

#[test]
fn a_system_call_from_supervisor_state_leaves_no_problem_state_pc() {
    let mut code = vec![li(11, SYSTEM_CALL), SC_0];
    code.resize(((BASE + VECTOR_SYSTEM_CALL - ENTRY) / 4) as usize, B_SELF);
    code.push(B_SELF);
    let run = run_kernel_from_entry(&kernel_elf(&code), "4.93", 100).unwrap();
    let kernel = run.thread0.expect("the run gives thread 0's position");
    let number = kernel.last_system_call.map(|call| call.number);
    assert_eq!(number, Some(u64::from(SYSTEM_CALL)));
    assert_eq!(kernel.last_problem_pc, None);
}

#[test]
fn a_refused_run_names_the_arguments_of_the_hypercall_and_the_system_call_that_led_to_it() {
    let run = run_kernel_from_entry(&program_elf(), "4.93", 10_000).unwrap();
    let KernelRunStop::Refused(HypercallRefusal::Unmodelled { number, .. }) = run.stop else {
        panic!("the run stopped at {:?}", run.stop);
    };
    assert_eq!(number, STOP_CALL);
    let kernel = run.thread0.expect("the run gives thread 0's position");
    let step = |step: Option<usize>| step.expect("a call");
    let hypercall_step = step(kernel.last_hypercall.map(|call| call.step));
    let system_call_step = step(kernel.last_system_call.map(|call| call.step));
    assert!(system_call_step < hypercall_step);
    assert_eq!(
        kernel.last_hypercall,
        Some(KernelHypercall {
            number: STOP_CALL,
            args: [3, 4, 5, 6, 7, 8, 9, 10],
            pc: VECTOR_SYSTEM_CALL + 4 * 9,
            step: hypercall_step,
        })
    );
    assert_eq!(
        kernel.last_system_call,
        Some(KernelSystemCall {
            number: u64::from(SYSTEM_CALL),
            pc: PROGRAM + 4 * 3,
            step: system_call_step,
        })
    );
    assert_eq!(kernel.last_problem_pc, Some(PROGRAM + 4 * 4));
    // The program made the storage call, and the kernel made none.
    assert_eq!(run.storage_requests, []);

    let idle = run.thread1.expect("the run gives thread 1's position");
    assert_eq!((idle.last_system_call, idle.last_problem_pc), (None, None));

    let up_to = |cap: usize| {
        let run = run_kernel_from_entry(&program_elf(), "4.93", cap).unwrap();
        run.thread0.expect("the run gives thread 0's position")
    };
    // The step before the system call left the thread at the `sc` of the
    // program's hypercall.
    let denied = up_to(system_call_step - 1);
    assert_eq!(denied.last_system_call, None);
    assert_eq!(denied.last_problem_pc, Some(PROGRAM + 4));
    let call = denied.last_hypercall.expect("the program's hypercall");
    assert_eq!((call.number, call.pc), (STORAGE_READ, PROGRAM + 4));
    // The step before the hypercall left it at the first word of the program.
    let entered = up_to(call.step - 1);
    assert_eq!(entered.last_problem_pc, Some(PROGRAM));
}

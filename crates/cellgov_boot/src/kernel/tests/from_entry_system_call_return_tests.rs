//! What a run records when its kernel returns from the system call of a
//! program.

use std::cell::RefCell;

use cellgov_diag::{Level, Record, Thread, Value};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_interrupt::{
    VECTOR_DECREMENTER, VECTOR_SYSTEM_CALL, VECTOR_SYSTEM_RESET_THREAD1,
};

use super::page_table::{hypercall, li, lis, ori, oris, DATA_RA_HIGH, ESID_EA, STOP_CALL, VSID};
use super::system_call::{
    enter_program, map_program, map_segment, place, FAR_DECREMENTER, PROGRAM, SC_0,
};
use super::*;
use crate::kernel::{run_kernel_watched, KernelRun, KernelServices};
use crate::{BootSink, GuestStream, Stream};

const FW_KERNEL: &str = "4.93";

/// The call that the kernel answers.
const ANSWERED: u32 = 141;
/// The call at which the kernel makes [`STOP_CALL`].
pub(super) const LAST: u32 = 142;
/// `lis r3, 0x8001` and `ori r3, r3, 2`: what the kernel returns for
/// [`ANSWERED`].
const ANSWER_IN_R3: [u32; 2] = [0x3C60_8001, 0x6063_0002];

const R1: u64 = ((ESID_EA as u64) << 16) | 0x1800;
const R13: u64 = 0x1234;

const RFID: u32 = 0x4C00_0024;

/// The records of the system calls, in order.
#[derive(Default)]
struct Calls(RefCell<Vec<Record>>);

impl BootSink for Calls {
    fn record(&self, stream: Stream, record: &Record) {
        if !record.event.name.starts_with("system_call") {
            return;
        }
        assert_eq!((stream, record.level), (Stream::LogOnly, Level::Debug));
        self.0.borrow_mut().push(record.clone());
    }
    fn guest_text(&self, _: GuestStream, _: &[u8]) {}
}

/// Runs `elf` to [`STOP_CALL`]. Returns the run, its records, and the step and
/// the hardware thread of each interrupt at a vector of `vectors`.
fn run_to_stop(elf: &[u8], vectors: &[u64]) -> (KernelRun, Vec<Record>, Vec<(u64, usize, u64)>) {
    let calls = Calls::default();
    let mut taken = Vec::new();
    let run = run_kernel_watched(
        elf,
        FW_KERNEL,
        10_000,
        &KernelServices::default(),
        &calls,
        &mut |rt, unit| {
            let ppu = rt.registry().get(unit).expect("the unit");
            let ppu = ppu.as_any().downcast_ref::<PpuExecutionUnit>();
            let pc = ppu.expect("a PPU").state().pc;
            if vectors.contains(&pc) {
                taken.push((pc, rt.steps_taken(), unit.raw()));
            }
        },
    )
    .unwrap();
    assert!(
        matches!(
            run.stop,
            KernelRunStop::Refused(HypercallRefusal::Unmodelled {
                number: STOP_CALL,
                ..
            })
        ),
        "the run stopped at {:?}",
        run.stop
    );
    (run, calls.0.into_inner(), taken)
}

/// Sets r1 and r13 to [`R1`] and [`R13`].
fn stack_and_thread() -> [u32; 4] {
    [
        li(1, 0),
        oris(1, 1, (R1 >> 16) as u32),
        ori(1, 1, R1 as u32 & 0xFFFF),
        li(13, R13 as u32),
    ]
}

/// The start of a system call handler, which stops the run at [`LAST`].
pub(super) fn stop_at_last() -> Vec<u32> {
    // `cmpwi r11, LAST` and `bne` past the stop.
    let mut code = vec![0x2C0B_0000 | LAST, 0x4082_000C];
    code.extend(hypercall(STOP_CALL));
    code
}

/// A program that makes [`ANSWERED`], changes r3 and makes [`LAST`].
const TWO_CALLS: [u32; 5] = [
    0x3960_0000 | ANSWERED,
    SC_0,
    0x3860_0007,
    0x3960_0000 | LAST,
    SC_0,
];

fn field(record: &Record, name: &str) -> u64 {
    match record.event.field(name) {
        Some(Value::Unsigned(value)) => *value,
        other => panic!("{name} is {other:?} in {record:?}"),
    }
}

fn assert_text(record: &Record, name: &str, text: &'static str) {
    assert_eq!(record.event.field(name), Some(&text.into()), "{name}");
}

/// Checks the records of [`TWO_CALLS`]: one return of [`ANSWER_IN_R3`], which
/// hardware thread `returns_on` made, and one call with no return. `calls`
/// has the two calls from the run.
fn assert_one_return(records: &[Record], calls: &[(u64, usize, u64)], returns_on: u8) {
    let [(_, first, _), (_, last, _)] = calls else {
        panic!("the calls of the program: {calls:?}");
    };
    let [returned, open] = records else {
        panic!("{records:?}");
    };
    assert_eq!(returned.event.name, "system_call_return");
    assert_text(returned, "call", "sys_timer_usleep (141)");
    assert_text(returned, "value", "CELL_EINVAL (0x80010002)");
    let expected = [
        ("pc", PROGRAM + 4),
        ("from", *first as u64),
        ("to", returned.at.step),
        ("r1", R1),
        ("r13", R13),
        ("vsid", u64::from(VSID)),
    ];
    for (name, value) in expected {
        assert_eq!(field(returned, name), value, "{name}");
    }
    assert_eq!(returned.at.thread, Some(Thread::Hardware(returns_on)));
    assert!((*first as u64..*last as u64).contains(&returned.at.step));

    assert_eq!(open.event.name, "system_call_open");
    assert_text(open, "end", "no return seen");
    assert_text(open, "call", "sys_timer_sleep (142)");
    assert_eq!(field(open, "step"), *last as u64);
}

#[test]
fn a_return_has_the_kernels_value_and_the_next_call_has_none_although_an_interrupt_returns_too() {
    // The decrementer is negative when the program starts and again when it
    // returns from its call. So one interrupt returns to the start of the
    // program, and one to the address where the call returned.
    let mut code = map_program();
    code.extend(stack_and_thread());
    code.extend(enter_program());
    let mut decrementer = FAR_DECREMENTER.to_vec();
    decrementer.push(RFID);
    place(&mut code, VECTOR_DECREMENTER, &decrementer);
    let mut handler = stop_at_last();
    // `li r4, -1` and `mtdec r4`.
    handler.extend([0x3880_FFFF, 0x7C96_03A6]);
    handler.extend(ANSWER_IN_R3);
    handler.push(RFID);
    place(&mut code, VECTOR_SYSTEM_CALL, &handler);
    place(&mut code, u64::from(DATA_RA_HIGH) << 16, &TWO_CALLS);

    let vectors = [VECTOR_DECREMENTER, VECTOR_SYSTEM_CALL];
    let elf = kernel_elf(&code);
    let (run, records, taken) = run_to_stop(&elf, &vectors);
    let order: Vec<u64> = taken.iter().map(|&(vector, ..)| vector).collect();
    assert_eq!(
        order,
        [
            VECTOR_DECREMENTER,
            VECTOR_SYSTEM_CALL,
            VECTOR_DECREMENTER,
            VECTOR_SYSTEM_CALL,
        ]
    );
    assert_one_return(&records, &[taken[1], taken[3]], 0);
    assert_eq!(run, run_kernel_from_entry(&elf, FW_KERNEL, 10_000).unwrap());
}

/// `ld rt, offset(r21)`.
fn load(rt: u32, offset: u32) -> u32 {
    0xE800_0000 | (rt << 21) | (21 << 16) | offset
}

/// `std rs, offset(r21)`.
fn store(rs: u32, offset: u32) -> u32 {
    0xF800_0000 | (rs << 21) | (21 << 16) | offset
}

#[test]
fn a_call_that_blocks_on_one_hardware_thread_gets_its_return_on_the_other() {
    // The handler on thread 0 saves the registers of the program's thread, and
    // thread 1 restores them and returns with its own `rfid`.
    // The saved registers lie past the page of the program, where the image
    // of the kernel ends.
    let saved = lis(21, DATA_RA_HIGH + 1);
    let mut code = map_program();
    code.extend(stack_and_thread());
    code.extend(FAR_DECREMENTER);
    code.extend(enter_program());
    let mut handler = stop_at_last();
    handler.extend(ANSWER_IN_R3);
    handler.extend([
        saved,
        // `mfsrr0 r5` and `mfsrr1 r6`.
        0x7CBA_02A6,
        0x7CDB_02A6,
        store(5, 8),
        store(6, 16),
        store(1, 24),
        store(3, 32),
        store(13, 40),
        li(22, 1),
        store(22, 0),
        B_SELF,
    ]);
    place(&mut code, VECTOR_SYSTEM_CALL, &handler);

    let mut resume = vec![
        saved,
        load(22, 0),
        // `cmpdi r22, 0`, and `beq` back to the load.
        0x2C36_0000,
        0x4182_FFF8,
    ];
    resume.extend(map_segment());
    resume.extend(FAR_DECREMENTER);
    resume.extend([
        load(5, 8),
        load(6, 16),
        // `mtsrr0 r5` and `mtsrr1 r6`.
        0x7CBA_03A6,
        0x7CDB_03A6,
        load(1, 24),
        load(3, 32),
        load(13, 40),
        RFID,
    ]);
    const RESUME: u64 = 0x2000;
    place(&mut code, RESUME, &resume);
    place(&mut code, u64::from(DATA_RA_HIGH) << 16, &TWO_CALLS);
    // Thread 1 starts at the word before the entry of thread 0.
    let mut words = vec![0x4800_0000 | (RESUME - VECTOR_SYSTEM_RESET_THREAD1) as u32];
    words.extend(code);
    let elf = elf_image(BASE, 0, &words, 0x104);

    let (_, records, calls) = run_to_stop(&elf, &[VECTOR_SYSTEM_CALL]);
    let threads: Vec<u64> = calls.iter().map(|&(.., unit)| unit).collect();
    assert_eq!(threads, [0, 1]);
    assert_one_return(&records, &calls, 1);
}

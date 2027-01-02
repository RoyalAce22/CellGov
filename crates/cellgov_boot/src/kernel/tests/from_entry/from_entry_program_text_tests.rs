//! The text that a run gives for the `sys_tty_write` calls of a program.

use std::cell::RefCell;

use cellgov_core::Runtime;
use cellgov_diag::{Level, Record, Value};
use cellgov_exec::ExecutionUnit;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ppu::{PpuExecutionUnit, PpuSnapshot};
use cellgov_ps3_abi::hw::ppu_interrupt::VECTOR_SYSTEM_CALL;
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_BYTES, PTE_R, SDR1_HTABORG, SLB_KP};
use cellgov_ps3_abi::hw::ppu_supervisor::SLB_VALID;
use cellgov_ps3_abi::lv1::call::WRITE_HTAB_ENTRY;
use cellgov_ps3_abi::lv2::syscall::TTY_WRITE;

use super::page_table::{
    hypercall, li, lis, ori, oris, send_r8, DATA_RA_HIGH, ESID_EA, PP_READ_WRITE, STOP_CALL, VSID,
};
use super::system_call::{enter_program, map_program, place, FAR_DECREMENTER, PROGRAM, SC_0};
use super::system_call_return::{stop_at_last, LAST};
use super::*;
use crate::kernel::from_entry::start_kernel;
use crate::kernel::program_text::{program_text, TEXT_LIMIT};
use crate::kernel::{run_kernel_watched, KernelServices};
use crate::{BootSink, GuestProcess, GuestStream, Stream};

const FW_KERNEL: &str = "4.93";
const CAP: usize = 10_000;

const PAGE: u64 = 0x1000;
/// The first page of the text. The pages up to [`UNMAPPED`] all show the one
/// real page at [`TEXT_REAL`].
const TEXT: u64 = PROGRAM + PAGE;
const TEXT_PAGES: u64 = TEXT_LIMIT / PAGE + 1;
const UNMAPPED: u64 = TEXT + TEXT_PAGES * PAGE;
const TEXT_REAL: u64 = ((DATA_RA_HIGH as u64) + 1) << 16;

/// The index of the page of [`KERNEL_ONLY`]. The page after [`UNMAPPED`].
const KERNEL_PAGE: u32 = TEXT_PAGES as u32 + 3;
/// The high half of the first address of the segment of [`KERNEL_ONLY`]. It is
/// the segment after that of the program, with the same VSID and Kp 1.
const KERNEL_SEGMENT: u32 = ESID_EA + 0x1000;
/// A page of the text that only the kernel can read, because its PP is 0.
///
/// [PPC-Book3 p:45 s:4.10.1] Kp is the key in problem state and Ks the key in privileged state. PP 00 gives no access with key 1 and read/write access with key 0.
const KERNEL_ONLY: u64 = ((KERNEL_SEGMENT as u64) << 16) + KERNEL_PAGE as u64 * PAGE;

// The kernel's data, in the page of the program, so that the program can
// change it.
const RECORD: u64 = 0x800;
const CURRENT: u64 = 0x900;
const THREAD: u64 = 0xA00;
const PROCESS_A: u64 = 0xB00;
const PROCESS_B: u64 = 0xB40;

const PID_A: u32 = 0x0100_0300;
const PID_B: u32 = 0x0100_0500;
const A: GuestProcess = GuestProcess::Id(PID_A);
const B: GuestProcess = GuestProcess::Id(PID_B);

/// Invalid UTF-8, a zero byte, and no line end.
const HEAD: [u8; 4] = [b'a', 0xFF, 0, b'b'];
const TAIL: [u8; 4] = [0xC3, b'\n', 0, b'z'];
const PROGRAM_TAIL: [u8; 4] = *b"end:";

/// What the program does.
enum Do {
    /// Writes to the channel from the buffer with this length.
    Write(u16, u64, u16),
    /// Makes the process at this offset the one of its thread.
    Become(u64),
    /// Puts this state in the kernel's record.
    State(u16),
}

/// One case for each kind of buffer. A length of 0xFFFF is 0xFFFF_FFFF,
/// because `li` extends its sign.
const STEPS: [Do; 14] = [
    Do::Write(0, TEXT, 4),
    Do::Write(3, TEXT - 4, 8),
    Do::Write(0, TEXT, 0),
    Do::Become(PROCESS_B),
    Do::Write(0, TEXT, 4),
    Do::State(1),
    Do::Write(0, TEXT, 4),
    Do::State(3),
    Do::Write(0, 0, 4),
    Do::Write(0, UNMAPPED, 4),
    Do::Write(0, UNMAPPED - 4, 8),
    Do::Write(0, KERNEL_ONLY, 4),
    Do::Write(0, u64::MAX - 7, 16),
    Do::Write(0, TEXT, 0xFFFF),
];

/// Loads the effective address `ea` into `register`.
fn load_ea(register: u32, ea: u64) -> Vec<u32> {
    if ea >> 32 != 0 {
        return vec![li(register, (ea & 0xFFFF) as u32)];
    }
    vec![
        li(register, 0),
        oris(register, register, (ea >> 16) as u32),
        ori(register, register, (ea & 0xFFFF) as u32),
    ]
}

/// The program and the kernel's data, as the bytes of one page.
fn program_page() -> Vec<u32> {
    let mut code = Vec::new();
    for step in &STEPS {
        match *step {
            Do::Write(channel, buffer, length) => {
                code.push(li(3, channel.into()));
                code.extend(load_ea(4, buffer));
                code.extend([li(5, length.into()), li(11, TTY_WRITE as u32), SC_0]);
            }
            Do::Become(process) => {
                code.extend(load_ea(6, PROGRAM + THREAD));
                code.extend(load_ea(7, PROGRAM + process));
                // `std r7, 128(r6)`.
                code.push(0xF8E6_0080);
            }
            Do::State(state) => {
                code.extend(load_ea(6, PROGRAM + RECORD));
                // `sth r7, 192(r6)`.
                code.extend([li(7, state.into()), 0xB0E6_00C0]);
            }
        }
    }
    code.extend([li(11, LAST), SC_0]);
    assert!(code.len() * 4 <= RECORD as usize);

    let mut page = vec![0; PAGE as usize];
    let mut put = |at: u64, bytes: &[u8]| {
        page[at as usize..][..bytes.len()].copy_from_slice(bytes);
    };
    for (word, at) in code.iter().zip((0..).step_by(4)) {
        put(at, &word.to_be_bytes());
    }
    // [OFW-4.93 lv2_kernel a:0x8000000000007E4C-0x8000000000007E80] The offsets that lead from SPRG0 to the process.
    put(RECORD + 192, &3u16.to_be_bytes());
    put(RECORD + 104, &(PROGRAM + CURRENT).to_be_bytes());
    put(CURRENT, &(PROGRAM + THREAD).to_be_bytes());
    put(THREAD + 128, &(PROGRAM + PROCESS_A).to_be_bytes());
    // [OFW-4.93 lv2_kernel a:0x800000000001A248] The word that `sys_process_getpid` returns.
    put(PROCESS_A + 40, &PID_A.to_be_bytes());
    put(PROCESS_B + 40, &PID_B.to_be_bytes());
    put(PAGE - 4, &PROGRAM_TAIL);
    words(&page)
}

fn text_page() -> Vec<u8> {
    let mut page = vec![b'.'; PAGE as usize];
    page[..4].copy_from_slice(&HEAD);
    page[PAGE as usize - 4..].copy_from_slice(&TAIL);
    page
}

fn words(bytes: &[u8]) -> Vec<u32> {
    let words = bytes.as_chunks().0.iter();
    words.map(|word| u32::from_be_bytes(*word)).collect()
}

/// The slot of the entry of the page of the segment with this index.
fn slot(page: u32) -> u32 {
    ((VSID ^ page) & 0x7FF) * 8
}

/// A kernel that sends `lv2:` to its console and enters the program. It
/// answers each system call with nothing, until [`LAST`].
fn elf() -> Vec<u8> {
    let mut code = vec![lis(8, 0x6C76), ori(8, 8, 0x323A)];
    code.extend(send_r8());
    code.extend(map_program());
    // `slbmte r13, r12` to entry 1.
    code.extend([
        li(12, 1),
        oris(12, 12, KERNEL_SEGMENT | (SLB_VALID >> 16) as u32),
        lis(13, VSID >> 4),
        ori(13, 13, ((VSID & 0xF) << 12) | SLB_KP as u32),
        0x7C00_0324 | (13 << 21) | (12 << 11),
    ]);
    let pages = (2..2 + TEXT_PAGES as u32).map(|page| (page, PP_READ_WRITE));
    for (page, pp) in pages.chain([(KERNEL_PAGE, 0)]) {
        code.extend([
            li(3, 0),
            li(4, slot(page)),
            lis(5, VSID >> 4),
            ori(5, 5, ((VSID & 0xF) << 12) | 1),
            lis(6, DATA_RA_HIGH + 1),
            ori(6, 6, pp),
        ]);
        code.extend(hypercall(WRITE_HTAB_ENTRY));
    }
    code.extend(load_ea(7, PROGRAM + RECORD));
    // `mtsprg0 r7`.
    code.push(0x7CF0_43A6);
    code.extend(FAR_DECREMENTER);
    code.extend(enter_program());
    let mut handler = stop_at_last();
    // `rfid`.
    handler.push(0x4C00_0024);
    place(&mut code, VECTOR_SYSTEM_CALL, &handler);
    place(&mut code, u64::from(DATA_RA_HIGH) << 16, &program_page());
    place(&mut code, TEXT_REAL, &words(&text_page()));
    kernel_elf(&code)
}

/// The text of a run, and its warnings without those about a hypercall, in
/// order.
#[derive(Default)]
struct Heard {
    text: RefCell<Vec<(GuestStream, Vec<u8>)>>,
    warnings: RefCell<Vec<Record>>,
}

impl BootSink for Heard {
    fn record(&self, stream: Stream, record: &Record) {
        if stream == Stream::Warnings {
            assert_eq!(record.level, Level::Warn);
            if record.event.name != "call_with_gap" {
                self.warnings.borrow_mut().push(record.clone());
            }
        }
    }
    fn guest_text(&self, stream: GuestStream, bytes: &[u8]) {
        self.text.borrow_mut().push((stream, bytes.to_vec()));
    }
}

/// The unit `unit` of `rt`.
fn ppu(rt: &Runtime, unit: UnitId) -> &PpuExecutionUnit {
    let unit = rt.registry().get(unit).expect("the unit").as_any();
    unit.downcast_ref().expect("a PPU")
}

/// Runs [`elf`] to its end, and gives `watch` each step.
fn heard(watch: &mut dyn FnMut(&Runtime, UnitId)) -> Heard {
    let heard = Heard::default();
    let services = KernelServices::default();
    let run = run_kernel_watched(&elf(), FW_KERNEL, CAP, &services, &heard, watch).unwrap();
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
    heard
}

#[test]
fn each_write_gives_its_bytes_and_process_and_one_warning_if_a_part_is_missing() {
    let heard = heard(&mut |_, _| {});

    let tty = |process, channel| GuestStream::Tty {
        process,
        unit: None,
        channel,
    };
    let limited = text_page().repeat((TEXT_LIMIT / PAGE) as usize);
    let expected = [
        (GuestStream::LogicalConsole, b"\0\0\0\0lv2:".to_vec()),
        (tty(A, 0), HEAD.to_vec()),
        (tty(A, 3), [PROGRAM_TAIL, HEAD].concat()),
        (tty(B, 0), HEAD.to_vec()),
        (tty(GuestProcess::Unknown, 0), HEAD.to_vec()),
        (tty(B, 0), TAIL.to_vec()),
        (tty(B, 0), limited),
    ];
    // The limited text is too long to print.
    assert!(heard.text.into_inner() == expected, "the text differs");

    let warnings = heard.warnings.into_inner();
    let missing: Vec<_> = warnings
        .iter()
        .map(|record| {
            assert_eq!(record.event.name, "program_text_cut");
            let field = |name| match record.event.field(name) {
                Some(Value::Unsigned(value)) => *value,
                other => panic!("{name} is {other:?}"),
            };
            let process = Value::Text(B.to_string().into());
            assert_eq!(record.event.field("process"), Some(&process));
            (field("buffer"), field("length"), field("taken"))
        })
        .collect();
    assert_eq!(
        missing,
        [
            (0, 4, 0),
            (UNMAPPED, 4, 0),
            (UNMAPPED - 4, 8, 4),
            (KERNEL_ONLY, 4, 0),
            (u64::MAX - 7, 16, 0),
            (TEXT, 0xFFFF_FFFF, TEXT_LIMIT),
        ]
    );
}

#[test]
fn a_kernel_with_no_known_layout_gives_no_process() {
    let mut calls = 0;
    heard(&mut |rt, unit| {
        let state = ppu(rt, unit).state();
        if state.pc != VECTOR_SYSTEM_CALL || calls > 0 {
            return;
        }
        calls += 1;
        let sup = state.supervisor().expect("supervisor registers");
        let arguments = [state.gpr[3], state.gpr[4], state.gpr[5]];
        let text = |firmware| {
            let text = program_text(firmware, arguments, sup, rt.memory());
            (text.process, text.bytes)
        };
        assert_eq!(text(FW_KERNEL), (A, HEAD.to_vec()));
        assert_eq!(text("4.92"), (GuestProcess::Unknown, HEAD.to_vec()));
    });
    assert_eq!(calls, 1);
}

/// All that a read of the text could change.
#[derive(PartialEq)]
struct Machine {
    steps: usize,
    time: cellgov_time::GuestTicks,
    memory: u64,
    sync: u64,
    provisional_reads: u64,
    units: [PpuSnapshot; 2],
}

impl Machine {
    fn of(rt: &Runtime) -> Self {
        Self {
            steps: rt.steps_taken(),
            time: rt.time(),
            memory: rt.committed_memory_hash(),
            sync: rt.sync_state_hash(),
            provisional_reads: rt.memory().provisional_read_count(),
            units: [0, 1].map(|id| ppu(rt, UnitId::new(id)).snapshot()),
        }
    }
}

/// Whether the page table entry of the first page of the text has its R bit.
fn text_is_referenced(rt: &Runtime) -> bool {
    let sup = ppu(rt, UnitId::new(0)).state().supervisor();
    let sdr1 = sup.and_then(|sup| sup.partition.sdr1()).expect("a table");
    let entry = (sdr1 & SDR1_HTABORG) + u64::from(slot(2)) * PTE_BYTES as u64;
    let range = ByteRange::new(GuestAddr::new(entry + 8), 8).expect("a range");
    let half = rt.memory().read(range).expect("the page table");
    let half = u64::from_be_bytes(*half.first_chunk().expect("a doubleword"));
    assert_ne!(half, 0, "no entry");
    half & PTE_R != 0
}

#[test]
fn a_run_that_reads_the_text_goes_through_the_states_of_a_run_that_does_not() {
    let mut with = Vec::new();
    let mut referenced = Vec::new();
    let heard = heard(&mut |rt, unit| {
        with.push(Machine::of(rt));
        if ppu(rt, unit).state().pc == VECTOR_SYSTEM_CALL {
            referenced.push(text_is_referenced(rt));
        }
    });
    assert_eq!(heard.text.into_inner().len(), 7);
    // The writes and the last call.
    assert_eq!(referenced, [false; 12]);

    let (mut rt, _) = start_kernel(&elf(), FW_KERNEL, CAP).unwrap();
    assert!(!with.is_empty());
    for expected in with {
        let mut step = rt.step().expect("a step");
        rt.commit_step(&mut step).expect("a commit");
        assert!(Machine::of(&rt) == expected, "step {}", expected.steps);
    }
}

#[test]
fn the_label_of_a_process_has_its_id_or_says_that_it_is_unknown() {
    assert_eq!(A.to_string(), "process 0x1000300");
    assert_eq!(GuestProcess::Unknown.to_string(), "process unknown");
}

/// The effective address of [`PROGRAM`] fits `load_ea`.
const _: () = assert!(PROGRAM >> 32 == 0 && PROGRAM >> 16 == ESID_EA as u64);

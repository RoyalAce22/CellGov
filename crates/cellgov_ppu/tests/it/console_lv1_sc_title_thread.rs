//! A thread with no supervisor registers, which runs a title with no
//! kernel, makes the ten `sc 1` calls of the `lv1_sc_return_registers`
//! console capture through the runtime's hypervisor.
//!
//! At 4.93 each call leaves r0, r3, r11, r12, CR, XER, LR and CTR as the
//! reference console's lv1 leaves them. At a firmware with no live table,
//! and with no firmware, a call that needs that table stops the run with
//! a named refusal.

use cellgov_lv1::HypercallRefusal;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::lv1::dispatch::UNKNOWN_HYPERCALL_R3;
use cellgov_time::Budget;

const PROBE: &str = "lv1_sc_return_registers";

/// The address of the `sc 1`.
const CODE: u64 = 0x1000;

/// `sc 1`, then `b .`.
const WORDS: [u32; 2] = [0x4400_0022, 0x4800_0000];

/// The CR the console probe sets before each call.
const CR_IN: u32 = 0x6E7D_ACBF;

/// The size in bytes of one case in the payload: the number, the XER
/// sent, the address 20 bytes before the `sc`, then r0, r3, r11, r12, CR,
/// XER, LR and CTR.
const CASE_BYTES: usize = 88;

/// The number past the end of the table that the console probe sends
/// first.
const PAST_THE_TABLE: u64 = 256;

/// get_logical_partition_id, a table entry that the console probe sends.
const TABLE_ENTRY: u64 = 74;

/// The registers the calls leave, in the order r0, r3, r11, r12, CR,
/// XER, LR and CTR.
type Registers = [u64; 8];

/// One case as the console ran it.
struct ConsoleCase {
    number: u64,
    xer: u64,
    sc: u64,
    after: Registers,
}

/// The mark that `ppu/main.c` puts in register `reg` before case `case`:
/// LR is register 32 and CTR is register 33.
fn mark(reg: u64, case: usize) -> u64 {
    0xC0DE_0000_0000_0000 | reg << 8 | case as u64
}

/// The console's cases, or `None` when the probe has no capture under the
/// reference profile.
fn console_cases() -> Option<Vec<ConsoleCase>> {
    let path = cellgov_micro_suite::reference_capture!(PROBE, "cgov_frame.bin")?;
    let frame = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(&frame[0..4], b"CGOV", "frame magic");
    let payload = &frame[8..];
    let word = |at: usize| u64::from_be_bytes(payload[at..at + 8].try_into().expect("8 bytes"));
    let count = word(0) as usize;
    assert_eq!(count, 10, "case count");
    assert_eq!(payload.len(), 8 + count * CASE_BYTES);
    Some(
        (0..count)
            .map(|case| {
                let w = |i: usize| word(8 + case * CASE_BYTES + 8 * i);
                ConsoleCase {
                    number: w(0),
                    xer: w(1),
                    sc: w(2) + 20,
                    after: [w(3), w(4), w(5), w(6), w(7), w(8), w(9), w(10)],
                }
            })
            .collect(),
    )
}

/// A runtime whose hypervisor answers for `firmware`, with one thread
/// with no supervisor registers at the `sc 1`. The thread holds the
/// console probe's marks and CR for case `case`, `number` in r11 and
/// `xer` in XER.
fn runtime(
    firmware: Option<&str>,
    number: u64,
    xer: u64,
    case: usize,
) -> (cellgov_core::Runtime, cellgov_event::UnitId) {
    let mut mem = GuestMemory::new(0x2000);
    for (i, w) in WORDS.iter().enumerate() {
        let range = ByteRange::new(GuestAddr::new(CODE + 4 * i as u64), 4).expect("range");
        mem.apply_commit(range, &w.to_be_bytes()).expect("mapped");
    }
    let mut rt = cellgov_core::Runtime::new(mem, Budget::new(1), 10_000);
    if let Some(fw) = firmware {
        rt.set_hypervisor_firmware(fw);
    }
    let id = rt.register_unit_with(|id| {
        let mut ppu = PpuExecutionUnit::new(id);
        let s = ppu.state_mut();
        s.pc = CODE;
        s.set_gpr(0, 0xC0DE_0000_0000_0000);
        s.set_gpr(3, 0xC0DE_0000_0000_0300);
        s.set_gpr(11, number);
        s.set_gpr(12, 0xC0DE_0000_0000_0C00);
        s.set_cr(CR_IN);
        s.set_xer(xer);
        s.set_lr(mark(32, case));
        s.set_ctr(mark(33, case));
        ppu
    });
    (rt, id)
}

fn ppu(rt: &cellgov_core::Runtime, id: cellgov_event::UnitId) -> &PpuExecutionUnit {
    rt.registry()
        .get(id)
        .and_then(|u| u.as_any().downcast_ref::<PpuExecutionUnit>())
        .expect("the PPU unit")
}

/// Steps `rt` until the thread steps past the `sc`, and returns its
/// [`Registers`].
fn step_past_sc(rt: &mut cellgov_core::Runtime, id: cellgov_event::UnitId) -> Registers {
    for _ in 0..8 {
        if ppu(rt, id).state().pc == CODE + 4 {
            break;
        }
        let mut step = rt.step().expect("a runnable PPU thread");
        rt.commit_step(&mut step).expect("the step commits");
    }
    let s = ppu(rt, id).state();
    assert_eq!(s.pc, CODE + 4, "the thread stepped past sc");
    [
        s.gpr[0],
        s.gpr[3],
        s.gpr[11],
        s.gpr[12],
        u64::from(s.cr()),
        s.xer(),
        s.lr(),
        s.ctr(),
    ]
}

/// The refusal that stops the run after the thread's `sc`.
fn refusal(rt: &mut cellgov_core::Runtime, id: cellgov_event::UnitId) -> HypercallRefusal {
    for _ in 0..8 {
        match rt.step() {
            Ok(mut step) => {
                rt.commit_step(&mut step).expect("the step commits");
            }
            Err(cellgov_core::StepError::HypercallRefused) => {
                assert_eq!(ppu(rt, id).state().pc, CODE, "the thread stays on sc");
                return rt.hypervisor().refusal().expect("a named refusal");
            }
            Err(e) => panic!("the run stopped with {e:?}"),
        }
    }
    panic!("no step refused the hypercall")
}

#[test]
fn each_4_93_hypercall_from_a_title_thread_leaves_its_registers_as_the_console_does() {
    let Some(cases) = console_cases() else {
        return;
    };
    for (i, case) in cases.iter().enumerate() {
        // The console's sc is at a different address. r11 of the return
        // through hrfid is the address after the sc.
        let mut expected = case.after;
        if expected[2] == case.sc + 4 {
            expected[2] = CODE + 4;
        }
        let (mut rt, id) = runtime(Some("4.93"), case.number, case.xer, i);
        assert_eq!(
            step_past_sc(&mut rt, id),
            expected,
            "case {i}: number {:#x}, XER {:#x}",
            case.number,
            case.xer
        );
    }
}

#[test]
fn a_title_thread_with_no_firmware_stops_with_a_problem_state_refusal() {
    for number in [PAST_THE_TABLE, TABLE_ENTRY] {
        let (mut rt, id) = runtime(None, number, 0, 0);
        assert!(
            matches!(
                refusal(&mut rt, id),
                HypercallRefusal::ProblemState { number: n, pc: CODE, .. } if n == number
            ),
            "number {number}"
        );
    }
}

#[test]
fn a_title_thread_at_a_firmware_with_no_live_table_gets_only_the_past_the_table_answer() {
    let (mut rt, id) = runtime(Some("3.70"), PAST_THE_TABLE, 0, 0);
    assert_eq!(step_past_sc(&mut rt, id)[1], UNKNOWN_HYPERCALL_R3);

    let (mut rt, id) = runtime(Some("3.70"), TABLE_ENTRY, 0, 0);
    assert!(matches!(
        refusal(&mut rt, id),
        HypercallRefusal::ProblemState {
            number: TABLE_ENTRY,
            pc: CODE,
            ..
        }
    ));
}

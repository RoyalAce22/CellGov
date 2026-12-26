//! A reservation across an `sc 1`, held to the `lv1_sc_reservation`
//! console capture.
//!
//! Facts: `topic:lv1.interrupt.reservation_loss`.

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_time::Budget;

const PROBE: &str = "lv1_sc_reservation";

const CASES: usize = 4;

/// The address of the program.
const CODE: u64 = 0x1000;
/// The reserved line.
const LINE: u64 = 0x2000;

const LWARX_R5_0_R30: u32 = 0x7CA0_F028;
const SC1: u32 = 0x4400_0022;
const NOP: u32 = 0x6000_0000;
const STWCX_R31_0_R30: u32 = 0x7FE0_F12D;
const BRANCH_TO_SELF: u32 = 0x4800_0000;

/// The CR0\[EQ\] bit of the CR.
const CR0_EQ: u32 = 1 << 29;

/// One case as the console ran it.
struct ConsoleCase {
    number: u64,
    /// The trials whose `stwcx.` stored.
    stored: u32,
    r3: u32,
}

/// The trial count and the console's cases.
fn console() -> (u32, [ConsoleCase; CASES]) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    assert_eq!(payload.len(), 4 * (1 + 4 * CASES));
    let word =
        |i: usize| u32::from_be_bytes(payload[4 * i..4 * i + 4].try_into().expect("4 bytes"));
    let trials = word(0);
    let cases = std::array::from_fn(|c| {
        assert_eq!(word(3 + 4 * c), trials, "case {c}: one r3 in every trial");
        ConsoleCase {
            number: u64::from(word(1 + 4 * c)),
            stored: word(2 + 4 * c),
            r3: word(4 + 4 * c),
        }
    });
    (trials, cases)
}

/// Runs one trial on a title thread at 4.93: `lwarx`, then `sc 1` with the
/// call number `number` (a `nop` for `None`), then `stwcx.` on the line.
/// Returns whether the `stwcx.` stored, and the low word of r3.
fn trial(number: Option<u64>) -> (bool, u32) {
    let call = if number.is_some() { SC1 } else { NOP };
    let words = [LWARX_R5_0_R30, call, STWCX_R31_0_R30, BRANCH_TO_SELF];
    let mut mem = GuestMemory::new(0x3000);
    for (i, word) in words.iter().enumerate() {
        let range = ByteRange::new(GuestAddr::new(CODE + 4 * i as u64), 4).expect("range");
        mem.apply_commit(range, &word.to_be_bytes())
            .expect("mapped");
    }
    let mut rt = cellgov_core::Runtime::new(mem, Budget::new(1), 100);
    rt.set_hypervisor_firmware("4.93");
    let id = rt.register_unit_with(|id| {
        let mut ppu = PpuExecutionUnit::new(id);
        let s = ppu.state_mut();
        s.pc = CODE;
        s.set_gpr(31, 0x5A5A_0000);
        s.set_gpr(11, number.unwrap_or_default());
        s.set_gpr(30, LINE);
        ppu
    });
    let state = |rt: &cellgov_core::Runtime| {
        let ppu = rt
            .registry()
            .get(id)
            .and_then(|u| u.as_any().downcast_ref::<PpuExecutionUnit>())
            .expect("the PPU unit");
        (ppu.state().pc, ppu.state().cr(), ppu.state().gpr[3])
    };
    for _ in 0..16 {
        if state(&rt).0 == CODE + 12 {
            break;
        }
        let mut step = rt.step().expect("a runnable PPU thread");
        rt.commit_step(&mut step).expect("the step commits");
    }
    let (pc, cr, r3) = state(&rt);
    assert_eq!(pc, CODE + 12, "the thread stepped past the stwcx.");
    let stored = cr & CR0_EQ != 0;
    let range = ByteRange::new(GuestAddr::new(LINE), 4).expect("range");
    let landed = rt.memory().read(range).expect("mapped");
    let expected = if stored { 0x5A5A_0000u32 } else { 0 };
    assert_eq!(landed.as_ref(), expected.to_be_bytes());
    (stored, r3 as u32)
}

#[test]
fn a_table_hypercall_loses_the_caller_s_reservation_and_a_number_past_the_table_keeps_it() {
    let (trials, console) = console();
    assert_eq!(console.each_ref().map(|case| case.number), [0, 256, 14, 74]);
    for (c, case) in console.iter().enumerate() {
        let number = (c != 0).then_some(case.number);
        let (stored, r3) = trial(number);
        assert_eq!(
            (if stored { trials } else { 0 }, r3),
            (case.stored, case.r3),
            "case {c}: number {number:?}"
        );
    }
}

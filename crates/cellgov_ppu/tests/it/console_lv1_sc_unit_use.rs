//! A thread with no supervisor registers runs the seven cases of the
//! `lv1_sc_unit_use` console capture in order: each case uses the
//! floating-point unit, both units, or neither, or sleeps first, then
//! makes an `sc 1` with number 74.
//!
//! At 4.93 each call leaves r3 and r12 as the reference console's lv1
//! leaves them: r12 holds MSR\[FP\] and MSR\[VXU\] after the thread used
//! each unit, and holds neither after the thread wakes from a sleep.

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_time::Budget;

const PROBE: &str = "lv1_sc_unit_use";

/// The address of the first case.
const CODE: u64 = 0x1000;

/// The size in bytes of one case in the payload: the kind, then r3, r11
/// and r12.
const CASE_BYTES: usize = 32;

/// `fadd f1,f1,f1`.
const FADD: u32 = 0xFC21_082A;
/// `vaddubm v1,v1,v1`.
const VADDUBM: u32 = 0x1021_0800;
/// `li r11,74`: get_logical_partition_id.
const LI_R11_74: u32 = 0x3960_004A;
/// `sc 1`.
const SC_1: u32 = 0x4400_0022;
/// `li r3,1000`.
const LI_R3_1000: u32 = 0x3860_03E8;
/// `li r11,141`: sys_timer_usleep.
const LI_R11_141: u32 = 0x3960_008D;
/// `sc`.
const SC: u32 = 0x4400_0002;
/// `b .`.
const B_SELF: u32 = 0x4800_0000;

/// One case as the console ran it.
struct ConsoleCase {
    kind: u64,
    r3: u64,
    r12: u64,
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
    assert_eq!(count, 7, "case count");
    assert_eq!(payload.len(), 8 + count * CASE_BYTES);
    Some(
        (0..count)
            .map(|case| {
                let w = |i: usize| word(8 + case * CASE_BYTES + 8 * i);
                ConsoleCase {
                    kind: w(0),
                    r3: w(1),
                    r12: w(3),
                }
            })
            .collect(),
    )
}

/// The first GPR that keeps a case's r12; the case's r3 goes 7 GPRs
/// higher.
const SAVE_R12: u32 = 14;

/// `mr ra,rs`: `or ra,rs,rs`.
const fn mr(ra: u32, rs: u32) -> u32 {
    0x7C00_0378 | rs << 21 | ra << 16 | rs << 11
}

/// The words of the cases in order, then `b .`, and the address of the
/// `b .`.
///
/// After each case's `sc 1`, case `i` copies r12 to GPR `SAVE_R12 + i`
/// and r3 to GPR `SAVE_R12 + 7 + i`.
fn program(cases: &[ConsoleCase]) -> (Vec<u32>, u64) {
    let mut words = Vec::new();
    for (i, case) in (0u32..).zip(cases) {
        match case.kind {
            0 => {}
            1 => words.push(FADD),
            2 => words.extend([FADD, VADDUBM]),
            3 => words.extend([LI_R3_1000, LI_R11_141, SC]),
            k => panic!("case kind {k}"),
        }
        words.extend([
            LI_R11_74,
            SC_1,
            mr(SAVE_R12 + i, 12),
            mr(SAVE_R12 + 7 + i, 3),
        ]);
    }
    let end = CODE + 4 * words.len() as u64;
    words.push(B_SELF);
    (words, end)
}

fn runtime(words: &[u32]) -> (cellgov_core::Runtime, cellgov_event::UnitId) {
    let mut mem = GuestMemory::new(0x2000);
    for (i, w) in words.iter().enumerate() {
        let range = ByteRange::new(GuestAddr::new(CODE + 4 * i as u64), 4).expect("range");
        mem.apply_commit(range, &w.to_be_bytes()).expect("mapped");
    }
    let mut rt = cellgov_core::Runtime::new(mem, Budget::new(1), 10_000);
    rt.set_hypervisor_firmware("4.93");
    let id = rt.register_unit_with(|id| {
        let mut ppu = PpuExecutionUnit::new(id);
        ppu.state_mut().pc = CODE;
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

#[test]
fn r12_of_each_4_93_hypercall_holds_the_units_the_title_thread_used_as_the_console_does() {
    let Some(cases) = console_cases() else {
        return;
    };
    let (words, end) = program(&cases);
    let (mut rt, id) = runtime(&words);
    for _ in 0..64 {
        if ppu(&rt, id).state().pc == end {
            break;
        }
        let mut step = rt.step().expect("a runnable PPU thread");
        rt.commit_step(&mut step).expect("the step commits");
    }
    let s = ppu(&rt, id).state();
    assert_eq!(s.pc, end, "the thread ran every case");
    for (i, case) in cases.iter().enumerate() {
        let r12 = s.gpr[SAVE_R12 as usize + i];
        let r3 = s.gpr[SAVE_R12 as usize + 7 + i];
        assert_eq!(
            [r3, r12],
            [case.r3, case.r12],
            "case {i}: kind {}",
            case.kind
        );
    }
}

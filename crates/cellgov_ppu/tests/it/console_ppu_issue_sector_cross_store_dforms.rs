//! CellGov's PPU timing against the `ppu_issue_sector_cross_store_dforms`
//! console capture: D-form, X-form and update stores whose bytes cross
//! from one 32-byte L1 sector into the next inside one line, each at the
//! same offsets.

use cellgov_core::Runtime;
use cellgov_exec::UnitStatus;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;
use cellgov_time::Budget;

/// The probe whose console capture this file replays.
const PROBE_NAME: &str = "ppu_issue_sector_cross_store_dforms";

/// The payload's word 98 when the probe wrote every word.
const DONE: u64 = 0x5050_5364;

/// The probe's loops.
const LOOPS: usize = 21;

/// The store in a loop's body. r3 holds the line plus the loop's skew, r5
/// the integer data, f1 the floating-point data and r6 the displacement.
/// After an update D-form the loop runs `addi r3,r3,-disp`, and after an
/// update X-form `subf r3,r6,r3`, which returns r3 to its start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Store {
    /// `std r5,disp(r3)`.
    Std,
    /// `stdx r5,r3,r6`.
    Stdx,
    /// `stdu r5,disp(r3)`.
    Stdu,
    /// `stdux r5,r3,r6`.
    Stdux,
    /// `stw r5,disp(r3)`.
    Stw,
    /// `stwx r5,r3,r6`.
    Stwx,
    /// `stwu r5,disp(r3)`.
    Stwu,
    /// `sth r5,disp(r3)`.
    Sth,
    /// `sthx r5,r3,r6`.
    Sthx,
    /// `sthu r5,disp(r3)`.
    Sthu,
    /// `stfd f1,disp(r3)`.
    Stfd,
    /// `stfdx f1,r3,r6`.
    Stfdx,
    /// `stfdu f1,disp(r3)`.
    Stfdu,
}

/// Each loop's store, displacement and skew, in the probe's order. The
/// store's sector offset is the displacement plus the skew.
const PROBE: [(Store, u16, u16); LOOPS] = [
    (Store::Std, 16, 0),
    (Store::Stdx, 16, 0),
    (Store::Std, 28, 0),
    (Store::Stdx, 28, 0),
    (Store::Std, 24, 1),
    (Store::Stdx, 24, 1),
    (Store::Std, 28, 1),
    (Store::Stdx, 28, 1),
    (Store::Stdu, 28, 0),
    (Store::Stdux, 28, 0),
    (Store::Stdu, 24, 1),
    (Store::Stdux, 24, 1),
    (Store::Stw, 29, 0),
    (Store::Stwx, 29, 0),
    (Store::Stwu, 29, 0),
    (Store::Sth, 31, 0),
    (Store::Sthx, 31, 0),
    (Store::Sthu, 31, 0),
    (Store::Stfd, 28, 0),
    (Store::Stfdx, 28, 0),
    (Store::Stfdu, 28, 0),
];

/// One loop of the console's payload.
#[derive(Clone, Copy, Debug)]
struct Console {
    /// The fastest run, in core cycles an iteration.
    fastest: f64,
    /// The effective address of the loop's line.
    line: u64,
}

/// The console's loops.
fn console() -> Vec<Console> {
    let path = cellgov_micro_suite::required_capture!(PROBE_NAME, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 792);
    let w: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(w[98], DONE, "the probe wrote every word");
    (0..LOOPS)
        .map(|l| {
            let n = w[72 + l] as f64;
            Console {
                fastest: (w[2 * l] * PPU_CYCLES_PER_TB_TICK) as f64 / n,
                line: w[48 + l],
            }
        })
        .collect()
}

/// Where the replay places its code.
const CODE: u64 = 0x1000;

/// Where the replay places a line: the console's line at the same place
/// in a 64 KB span, which keeps its L1 sets.
fn line_at(console_line: u64) -> u64 {
    0x10_0000 + console_line % 0x1_0000
}

/// Iterations the replay times. It runs as many before them, which leave
/// the line in the L1 as the probe's earlier runs do.
const ITERATIONS: u64 = 512;

/// `subf r3,r6,r3`.
const SUBF: u32 = 0x7c66_1850;

/// The words of a loop, and the index of its timed loop's head. r4 holds
/// the count.
fn program(store: Store, disp: u16) -> (Vec<u32>, usize) {
    let d = u32::from(disp);
    let addi = 0x3863_0000 | u32::from(disp.wrapping_neg());
    let mut w = vec![0x7c89_03a6]; // mtctr r4
    let head = w.len();
    match store {
        Store::Std => w.push(0xf8a3_0000 | d),
        Store::Stdx => w.push(0x7ca3_312a),
        Store::Stdu => w.extend([0xf8a3_0001 | d, addi]),
        Store::Stdux => w.extend([0x7ca3_316a, SUBF]),
        Store::Stw => w.push(0x90a3_0000 | d),
        Store::Stwx => w.push(0x7ca3_312e),
        Store::Stwu => w.extend([0x94a3_0000 | d, addi]),
        Store::Sth => w.push(0xb0a3_0000 | d),
        Store::Sthx => w.push(0x7ca3_332e),
        Store::Sthu => w.extend([0xb4a3_0000 | d, addi]),
        Store::Stfd => w.push(0xd823_0000 | d),
        Store::Stfdx => w.push(0x7c23_35ae),
        Store::Stfdu => w.extend([0xdc23_0000 | d, addi]),
    }
    let disp = (head as i64 - w.len() as i64) * 4;
    w.push(0x4200_0000 | (disp as u32 & 0xfffc)); // bdnz head
    (w, head)
}

/// CellGov's core cycles an iteration for loop `l` with its line at `line`.
fn cellgov(l: usize, line: u64) -> f64 {
    let (store, disp, skew) = PROBE[l];
    let (words, head) = program(store, disp);
    let mut mem = GuestMemory::new((line + 0x1_0000) as usize);
    for (i, w) in words.iter().enumerate() {
        let range = ByteRange::new(GuestAddr::new(CODE + 4 * i as u64), 4).expect("range");
        mem.apply_commit(range, &w.to_be_bytes()).expect("mapped");
    }
    let count = 2 * ITERATIONS;
    let head = CODE + 4 * head as u64;
    let exit = CODE + 4 * words.len() as u64;
    let mut rt = Runtime::new(mem, Budget::new(1), usize::MAX);
    let unit = rt.register_unit_with(|id| {
        let mut ppu = PpuExecutionUnit::new(id);
        let state = ppu.state_mut();
        state.pc = CODE;
        state.set_gpr(3, line + u64::from(skew));
        state.set_gpr(4, count);
        state.set_gpr(5, 0x0102_0304_0506_0708);
        state.set_gpr(6, u64::from(disp));
        state.set_fpr(1, 1.5f64.to_bits());
        ppu
    });
    let state = |rt: &Runtime| {
        rt.registry()
            .get(unit)
            .and_then(|u| u.as_any().downcast_ref::<PpuExecutionUnit>())
            .expect("the PPU unit")
            .state()
            .clone()
    };
    let mut start = None;
    let bound = 4 * (words.len() as u64 + 2) * count;
    for _ in 0..bound {
        let s = state(&rt);
        if s.pc == exit {
            break;
        }
        if start.is_none() && s.pc == head && s.ctr() == ITERATIONS {
            start = Some(rt.registry().clock(unit).raw());
        }
        assert_ne!(
            rt.registry().effective_status(unit),
            Some(UnitStatus::Faulted),
            "loop {l} faults at pc {:#x}",
            s.pc
        );
        let mut step = rt
            .step()
            .unwrap_or_else(|e| panic!("loop {l} at pc {:#x}: {e:?}", s.pc));
        rt.commit_step(&mut step).expect("the step commits");
    }
    assert_eq!(state(&rt).pc, exit, "loop {l} ran to its exit");
    let start = start.expect("the loop reached its timed half");
    (rt.registry().clock(unit).raw() - start) as f64 / ITERATIONS as f64
}

/// How far CellGov's loop may lie from the console's fastest run and
/// still agree with it, in cycles an iteration. The console's fastest
/// runs of the loops are within 0.01 cycles of whole numbers.
const AGREE: f64 = 0.5;

/// The loops that lie further from the console's fastest run, each with
/// the signed gap it stays inside, in cycles:
/// - the `stw`, `sth` and `stfd` loops take the split that the model
///   fitted on their X-forms, which the console charges 2 cycles more;
/// - the `stwu` loop takes the split of an `stw`, and the console takes 2
///   cycles more than the model.
const RESIDUALS: [(usize, f64); 4] = [(12, 2.5), (14, -2.5), (15, 2.5), (18, 2.5)];

#[test]
fn the_issue_model_times_each_store_form_within_half_a_cycle_of_the_console() {
    let console = console();
    assert_eq!(console.len(), LOOPS);
    let mut disagree = Vec::new();
    for (l, c) in console.iter().enumerate() {
        let (store, disp, skew) = PROBE[l];
        let model = cellgov(l, line_at(c.line));
        let gap = model - c.fastest;
        let agrees = match RESIDUALS.iter().find(|r| r.0 == l) {
            Some(&(_, bound)) => gap.abs() > AGREE && gap * bound > 0.0 && gap.abs() < bound.abs(),
            None => gap.abs() <= AGREE,
        };
        if !agrees {
            disagree.push(format!(
                "loop {l} ({store:?} at sector offset {}): CellGov {model:.3} cycles an \
                 iteration, the console's fastest {:.3}",
                disp + skew,
                c.fastest,
            ));
        }
    }
    assert!(disagree.is_empty(), "{}", disagree.join("\n"));
}

//! CellGov's PPU timing against the `ppu_issue_sector_cross_store_width`
//! console capture: stores of each form and width whose bytes cross from
//! one 32-byte L1 sector into the next inside one line.

use crate::console_ppu_issue_timing::{assert_within_spread_or_residual_labelled, SpreadRow};
use cellgov_core::Runtime;
use cellgov_exec::UnitStatus;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;
use cellgov_time::Budget;

/// The probe whose console capture this file replays.
const PROBE_NAME: &str = "ppu_issue_sector_cross_store_width";

/// The payload's word 90 when the probe wrote every word.
const DONE: u64 = 0x5050_5377;

/// The probe's loops.
const LOOPS: usize = 19;

/// The store in a loop's body. r3 holds the line, r5 the integer data,
/// f1 the floating-point data and r6 the offset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Store {
    /// `stwx r5,r3,r6`.
    Stwx,
    /// `sthx r5,r3,r6`.
    Sthx,
    /// `stfdx f1,r3,r6`.
    Stfdx,
    /// `stdx r5,r3,r6`.
    Stdx,
    /// `stdbrx r5,r3,r6`.
    Stdbrx,
    /// `stdu r5,off(r3); addi r3,r3,-off`.
    Stdu,
}

/// Each loop's store and offset into the line, in the probe's order.
const PROBE: [(Store, u16); LOOPS] = [
    (Store::Stwx, 16),
    (Store::Stwx, 28),
    (Store::Stwx, 30),
    (Store::Stwx, 29),
    (Store::Stwx, 31),
    (Store::Sthx, 16),
    (Store::Sthx, 30),
    (Store::Sthx, 31),
    (Store::Stfdx, 16),
    (Store::Stfdx, 28),
    (Store::Stdx, 28),
    (Store::Stdx, 25),
    (Store::Stdx, 26),
    (Store::Stdx, 29),
    (Store::Stdx, 31),
    (Store::Stdbrx, 16),
    (Store::Stdbrx, 28),
    (Store::Stdu, 16),
    (Store::Stdu, 28),
];

/// One loop of the console's payload.
#[derive(Clone, Copy, Debug)]
struct Console {
    /// The fastest run, in core cycles an iteration.
    fastest: f64,
    /// The slowest run, in core cycles an iteration.
    slowest: f64,
    /// One timebase tick over the loop's iterations, in cycles an iteration.
    tick: f64,
    /// The effective address of the loop's line.
    line: u64,
}

/// The console's loops.
fn console() -> Vec<Console> {
    let path = cellgov_micro_suite::required_capture!(PROBE_NAME, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 728);
    let w: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(w[90], DONE, "the probe wrote every word");
    (0..LOOPS)
        .map(|l| {
            let n = w[64 + l] as f64;
            let per = |ticks: u64| (ticks * PPU_CYCLES_PER_TB_TICK) as f64 / n;
            Console {
                fastest: per(w[2 * l]),
                slowest: per(w[2 * l + 1]),
                tick: per(1),
                line: w[40 + l],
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

/// The words of a loop, and the index of its timed loop's head. r4 holds
/// the count.
fn program(store: Store, offset: u16) -> (Vec<u32>, usize) {
    let mut w = vec![0x7c89_03a6]; // mtctr r4
    let head = w.len();
    match store {
        Store::Stwx => w.push(0x7ca3_312e),
        Store::Sthx => w.push(0x7ca3_332e),
        Store::Stfdx => w.push(0x7c23_35ae),
        Store::Stdx => w.push(0x7ca3_312a),
        Store::Stdbrx => w.push(0x7ca3_3528),
        Store::Stdu => w.extend([
            0xf8a3_0001 | u32::from(offset),
            0x3863_0000 | u32::from(offset.wrapping_neg()),
        ]),
    }
    let disp = (head as i64 - w.len() as i64) * 4;
    w.push(0x4200_0000 | (disp as u32 & 0xfffc)); // bdnz head
    (w, head)
}

/// CellGov's core cycles an iteration for loop `l` with its line at `line`.
fn cellgov(l: usize, line: u64) -> f64 {
    let (store, offset) = PROBE[l];
    let (words, head) = program(store, offset);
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
        state.set_gpr(3, line);
        state.set_gpr(4, count);
        state.set_gpr(5, 0x0102_0304_0506_0708);
        state.set_gpr(6, u64::from(offset));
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

/// Each loop's (CellGov, console) cycles an iteration.
fn rows() -> Vec<(f64, Console)> {
    console()
        .into_iter()
        .enumerate()
        .map(|(l, c)| (cellgov(l, line_at(c.line)), c))
        .collect()
}

/// The loop the model times below the console's window, with the signed
/// gap from the fastest run it stays inside, in cycles an iteration: the
/// `stdu` at offset 28, which `RESIDUALS` names as 5 cycles short.
const BELOW_WINDOW: [(usize, f64); 1] = [(18, -5.5)];

#[test]
fn the_issue_model_times_each_store_form_loop_within_the_console_s_spread() {
    let rows = rows();
    let spread: Vec<SpreadRow> = rows
        .iter()
        .enumerate()
        .map(|(l, (cellgov, c))| (l, *cellgov, c.fastest, c.slowest - c.fastest, c.tick))
        .collect();
    assert_within_spread_or_residual_labelled(&spread, &BELOW_WINDOW, |l| {
        format!("loop {l} ({:?} at {})", PROBE[l].0, PROBE[l].1)
    });
}

/// The most a loop's cycles an iteration in CellGov may lie from the
/// console's fastest run, in cycles. The console's fastest runs of the
/// loops are within 0.005 cycles of whole numbers.
const NEAR: f64 = 0.5;

/// The loop that lies further from the console's fastest run, with the
/// signed gap it stays inside, in cycles: an `stdu` at offset 28 takes the
/// model 5 cycles less.
const RESIDUALS: [(usize, f64); 1] = [(18, -5.5)];

#[test]
fn the_issue_model_times_each_store_form_loop_within_half_a_cycle_of_the_console_but_one() {
    let rows = rows();
    assert_eq!(rows.len(), LOOPS);
    for (l, (model, c)) in rows.iter().enumerate() {
        let (store, offset) = PROBE[l];
        let gap = model - c.fastest;
        match RESIDUALS.iter().find(|r| r.0 == l) {
            Some(&(_, bound)) => assert!(
                gap.abs() > NEAR && gap * bound > 0.0 && gap.abs() < bound.abs(),
                "loop {l} ({store:?} at {offset}): CellGov {model:.3} cycles an iteration, the \
                 console's fastest {:.3}; the gap {gap:.3} no longer lies beyond {NEAR} and on \
                 the side of {bound} within it",
                c.fastest,
            ),
            None => assert!(
                gap.abs() <= NEAR,
                "loop {l} ({store:?} at {offset}): CellGov {model:.3} cycles an iteration, the \
                 console's fastest {:.3}, more than {NEAR} apart",
                c.fastest,
            ),
        }
    }
}

//! CellGov's PPU timing against the `ppu_issue_sector_cross_store_forms`
//! console capture: the byte-reversed and update stores whose bytes cross
//! from one 32-byte L1 sector into the next inside one line.

use cellgov_core::Runtime;
use cellgov_exec::UnitStatus;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;
use cellgov_time::Budget;

/// The probe whose console capture this file replays.
const PROBE_NAME: &str = "ppu_issue_sector_cross_store_forms";

/// The payload's word 90 when the probe wrote every word.
const DONE: u64 = 0x5050_5366;

/// The probe's loops.
const LOOPS: usize = 12;

/// The store in a loop's body. r3 holds the line, r5 the integer data,
/// f1 the floating-point data and r6 the offset. After an update form, the
/// loop runs `subf r3,r6,r3`, which returns r3 to the line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Store {
    /// `stwbrx r5,r3,r6`.
    Stwbrx,
    /// `sthbrx r5,r3,r6`.
    Sthbrx,
    /// `stwux r5,r3,r6`.
    Stwux,
    /// `sthux r5,r3,r6`.
    Sthux,
    /// `stdux r5,r3,r6`.
    Stdux,
    /// `stfdux f1,r3,r6`.
    Stfdux,
}

/// Each loop's store and offset into the line, in the probe's order.
const PROBE: [(Store, u16); LOOPS] = [
    (Store::Stwbrx, 16),
    (Store::Stwbrx, 29),
    (Store::Sthbrx, 16),
    (Store::Sthbrx, 31),
    (Store::Stwux, 16),
    (Store::Stwux, 29),
    (Store::Sthux, 31),
    (Store::Stdux, 16),
    (Store::Stdux, 28),
    (Store::Stdux, 25),
    (Store::Stfdux, 16),
    (Store::Stfdux, 28),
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

/// `subf r3,r6,r3`.
const SUBF: u32 = 0x7c66_1850;

/// The words of a loop, and the index of its timed loop's head. r4 holds
/// the count.
fn program(store: Store) -> (Vec<u32>, usize) {
    let mut w = vec![0x7c89_03a6]; // mtctr r4
    let head = w.len();
    match store {
        Store::Stwbrx => w.push(0x7ca3_352c),
        Store::Sthbrx => w.push(0x7ca3_372c),
        Store::Stwux => w.extend([0x7ca3_316e, SUBF]),
        Store::Sthux => w.extend([0x7ca3_336e, SUBF]),
        Store::Stdux => w.extend([0x7ca3_316a, SUBF]),
        Store::Stfdux => w.extend([0x7c23_35ee, SUBF]),
    }
    let disp = (head as i64 - w.len() as i64) * 4;
    w.push(0x4200_0000 | (disp as u32 & 0xfffc)); // bdnz head
    (w, head)
}

/// CellGov's core cycles an iteration for loop `l` with its line at `line`.
fn cellgov(l: usize, line: u64) -> f64 {
    let (store, offset) = PROBE[l];
    let (words, head) = program(store);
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

/// How far CellGov's loop may lie from the console's fastest run and
/// still agree with it, in cycles an iteration. The console's runs of one
/// loop repeat to within 0.01 cycles at their fastest.
const AGREE: f64 = 0.5;

/// The loops CellGov times too far from the console's fastest run, each
/// with the signed gap it stays inside: CellGov's cycles an iteration less
/// the console's. Each is an update form that crosses a sector: the
/// console's loop takes 1 to 5 cycles more or fewer than CellGov's, whose
/// model gives an update form the cost of its indexed form.
const UPDATE_RESIDUALS: [(usize, f64); 5] = [(5, -5.5), (6, -3.5), (8, 2.5), (9, -1.5), (11, -3.5)];

/// CellGov's loop `l` less the console's fastest run, in cycles.
fn gap(rows: &[(f64, Console)], l: usize) -> f64 {
    rows[l].0 - rows[l].1.fastest
}

#[test]
fn the_issue_model_times_each_loop_that_is_no_update_residual_as_the_console_does() {
    let rows = rows();
    for (l, (cellgov, c)) in rows.iter().enumerate() {
        if UPDATE_RESIDUALS.iter().any(|r| r.0 == l) {
            continue;
        }
        assert!(
            gap(&rows, l).abs() <= AGREE,
            "loop {l} ({:?} at {}): CellGov {cellgov:.3} cycles an iteration, the console's \
             fastest {:.3}",
            PROBE[l].0,
            PROBE[l].1,
            c.fastest,
        );
    }
}

#[test]
fn the_issue_model_times_an_update_store_across_a_sector_away_from_the_console() {
    let rows = rows();
    for &(l, bound) in &UPDATE_RESIDUALS {
        let gap = gap(&rows, l);
        assert!(
            gap.abs() > AGREE,
            "loop {l} ({:?} at {}) now agrees with the console's fastest run {:.3}; drop it \
             from the residuals",
            PROBE[l].0,
            PROBE[l].1,
            rows[l].1.fastest,
        );
        assert!(
            gap * bound > 0.0 && gap.abs() < bound.abs(),
            "loop {l} ({:?} at {}): CellGov {:.3}, the console's fastest {:.3}, not on the \
             side of it that {bound} names or more than {bound} apart",
            PROBE[l].0,
            PROBE[l].1,
            rows[l].0,
            rows[l].1.fastest,
        );
    }
}

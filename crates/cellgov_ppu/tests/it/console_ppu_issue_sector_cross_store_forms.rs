//! CellGov's PPU timing against the `ppu_issue_sector_cross_store_forms`
//! console captures: the byte-reversed and update stores whose bytes cross
//! from one 32-byte L1 sector into the next inside one line. The
//! `ppu_issue_sector_cross_store_forms_offsets` capture adds an `stwux`
//! and an `stdux` at the sector offsets the first capture did not time.

use cellgov_core::Runtime;
use cellgov_exec::UnitStatus;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;
use cellgov_time::Budget;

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

/// One console capture: its probe, the payload's word 90 when the probe
/// wrote every word, and each loop's store and offset into the line, in
/// the probe's order.
struct Capture {
    /// The probe whose console capture the row replays.
    probe: &'static str,
    /// The payload's word 90 when the probe wrote every word.
    done: u64,
    /// Each loop's store and offset into the line.
    loops: &'static [(Store, u16)],
    /// The loops that the model times more than [`AGREE`] above the
    /// console's fastest run, each with the most cycles an iteration it
    /// may lie above it.
    residuals: &'static [(usize, f64)],
}

/// The bound of an `stdux` loop across a sector.
///
/// The model gives each such loop 2 cycles more than the console. Its
/// `subf` reaches the next store's address 3 cycles after its data
/// latency, as on the console. An `stdux` has the microword count of an
/// `std`, so the model adds no cycles to its split, and the 2 cycles
/// stay open.
const STDUX_ACROSS: f64 = 2.5;

/// The captures, sorted by probe name.
const CAPTURES: [Capture; 2] = [
    Capture {
        probe: "ppu_issue_sector_cross_store_forms",
        done: 0x5050_5366,
        loops: &[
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
        ],
        residuals: &[(8, STDUX_ACROSS), (9, STDUX_ACROSS)],
    },
    Capture {
        probe: "ppu_issue_sector_cross_store_forms_offsets",
        done: 0x5050_5367,
        loops: &[
            (Store::Stwux, 30),
            (Store::Stwux, 31),
            (Store::Stdux, 26),
            (Store::Stdux, 27),
            (Store::Stdux, 29),
            (Store::Stdux, 30),
            (Store::Stdux, 31),
        ],
        residuals: &[
            (2, STDUX_ACROSS),
            (3, STDUX_ACROSS),
            (4, STDUX_ACROSS),
            (5, STDUX_ACROSS),
            (6, STDUX_ACROSS),
        ],
    },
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
fn console(capture: &Capture) -> Vec<Console> {
    let path = cellgov_micro_suite::required_capture!(capture.probe, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 728);
    let w: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(
        w[90], capture.done,
        "{}: the probe wrote every word",
        capture.probe
    );
    (0..capture.loops.len())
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

/// CellGov's core cycles an iteration for loop `l` of `capture` with its
/// line at `line`.
fn cellgov(capture: &Capture, l: usize, line: u64) -> f64 {
    let (store, offset) = capture.loops[l];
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
fn rows(capture: &Capture) -> Vec<(f64, Console)> {
    console(capture)
        .into_iter()
        .enumerate()
        .map(|(l, c)| (cellgov(capture, l, line_at(c.line)), c))
        .collect()
}

/// How far CellGov's loop may lie from the console's fastest run and
/// still agree with it, in cycles an iteration. The console's runs of one
/// loop repeat to within 0.01 cycles at their fastest.
const AGREE: f64 = 0.5;

#[test]
fn the_issue_model_times_each_loop_within_half_a_cycle_of_the_console_but_each_stdux_across_a_sector_above_it(
) {
    for capture in &CAPTURES {
        let rows = rows(capture);
        assert_eq!(rows.len(), capture.loops.len(), "{}", capture.probe);
        for (l, (cellgov, c)) in rows.iter().enumerate() {
            let gap = cellgov - c.fastest;
            let agrees = match capture.residuals.iter().find(|r| r.0 == l) {
                Some(&(_, bound)) => gap > AGREE && gap <= bound,
                None => gap.abs() <= AGREE,
            };
            assert!(
                agrees,
                "{}: loop {l} ({:?} at {}): CellGov {cellgov:.3} cycles an iteration, the \
                 console's fastest {:.3}",
                capture.probe, capture.loops[l].0, capture.loops[l].1, c.fastest,
            );
        }
    }
}

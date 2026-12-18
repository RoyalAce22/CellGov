//! CellGov's PPU timing against the `ppu_issue_sector_cross_store`
//! console capture: an integer doubleword store whose bytes cross from
//! one 32-byte L1 sector into the next inside one line.

use crate::console_ppu_issue_timing::{assert_within_spread_or_residual_labelled, SpreadRow};
use cellgov_core::Runtime;
use cellgov_exec::UnitStatus;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;
use cellgov_time::Budget;

/// The probe whose console capture this file replays.
const PROBE_NAME: &str = "ppu_issue_sector_cross_store";

/// The payload's word 26 when the probe wrote every word.
const DONE: u64 = 0x5050_5373;

/// The probe's loops.
const LOOPS: usize = 3;

/// The offset into the loop's line of each loop's `std`, in the probe's
/// order: inside one sector, ending at the sector's end, and across two
/// sectors with each word half in one.
const OFFSETS: [u16; LOOPS] = [16, 24, 28];

/// One loop of the console's payload.
#[derive(Clone, Copy, Debug)]
struct Console {
    /// The fastest run, in core cycles per iteration.
    fastest: f64,
    /// The slowest run, in core cycles per iteration.
    slowest: f64,
    /// One timebase tick over the loop's iterations, in cycles per iteration.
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
    assert_eq!(p.len(), 216);
    let w: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(w[26], DONE, "the probe wrote every word");
    (0..LOOPS)
        .map(|l| {
            let n = w[16 + l] as f64;
            let per = |ticks: u64| (ticks * PPU_CYCLES_PER_TB_TICK) as f64 / n;
            Console {
                fastest: per(w[2 * l]),
                slowest: per(w[2 * l + 1]),
                tick: per(1),
                line: w[8 + l],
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

/// The iterations that the replay times. The same number runs first and
/// leaves the line in the L1, as the probe's earlier runs do.
const ITERATIONS: u64 = 512;

/// The words of a loop, and the index of its timed loop's head. r3 holds
/// the line, r4 the count and r5 the stored doubleword.
fn program(offset: u16) -> (Vec<u32>, usize) {
    let mut w = vec![0x7c89_03a6]; // mtctr r4
                                   // No-ops place the head on a 32-byte boundary, as the probe's
                                   // `.p2align 5` does.
    w.resize(8, 0x6000_0000); // nop
    let head = w.len();
    w.push(0xf8a3_0000 | u32::from(offset)); // std r5,offset(r3)
    let disp = (head as i64 - w.len() as i64) * 4;
    w.push(0x4200_0000 | (disp as u32 & 0xfffc)); // bdnz head
    (w, head)
}

/// CellGov's core cycles per iteration for the loop that stores at `offset`
/// in the line at `line`.
fn cellgov(offset: u16, line: u64) -> f64 {
    let (words, head) = program(offset);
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
            "the std at {offset} faults at pc {:#x}",
            s.pc
        );
        let mut step = rt
            .step()
            .unwrap_or_else(|e| panic!("the std at {offset} at pc {:#x}: {e:?}", s.pc));
        rt.commit_step(&mut step).expect("the step commits");
    }
    assert_eq!(state(&rt).pc, exit, "the std at {offset} ran to its exit");
    let start = start.expect("the loop reached its timed half");
    (rt.registry().clock(unit).raw() - start) as f64 / ITERATIONS as f64
}

/// Each loop's (CellGov, console) cycles per iteration.
fn rows() -> Vec<(f64, Console)> {
    console()
        .into_iter()
        .enumerate()
        .map(|(l, c)| (cellgov(OFFSETS[l], line_at(c.line)), c))
        .collect()
}

#[test]
fn the_issue_model_times_each_store_loop_within_the_console_s_spread() {
    let spread: Vec<SpreadRow> = rows()
        .iter()
        .enumerate()
        .map(|(l, (cellgov, c))| (l, *cellgov, c.fastest, c.slowest - c.fastest, c.tick))
        .collect();
    assert_within_spread_or_residual_labelled(&spread, &[], |l| {
        format!("the std at sector offset {}", OFFSETS[l] % 32)
    });
}

#[test]
fn a_doubleword_store_pays_the_split_only_when_its_bytes_cross_a_sector() {
    let rows = rows();
    for (who, cycles) in [
        ("CellGov", rows.iter().map(|r| r.0).collect::<Vec<_>>()),
        ("console", rows.iter().map(|r| r.1.fastest).collect()),
    ] {
        let spread = rows[0].1.slowest - rows[0].1.fastest;
        assert!(
            (cycles[1] - cycles[0]).abs() <= spread,
            "{who}: the std ending at its sector's end at {:.2} cycles, the aligned one at {:.2}",
            cycles[1],
            cycles[0],
        );
        assert!(
            cycles[2] > 4.0 * cycles[0],
            "{who}: the crossing std at {:.2} cycles pays the split over the aligned one at \
             {:.2}",
            cycles[2],
            cycles[0],
        );
    }
}

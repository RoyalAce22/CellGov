//! CellGov's PPU timing against the `ppu_issue_sector_cross_stwu_follow`
//! console capture: an `stwu` whose bytes cross from one 32-byte L1
//! sector into the next, when the instruction after it does not read the
//! register it updates, beside an `stwx` and the `stwu; addi` loop.

use cellgov_core::Runtime;
use cellgov_exec::UnitStatus;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;
use cellgov_time::Budget;

/// The probe whose console capture this file replays.
const PROBE_NAME: &str = "ppu_issue_sector_cross_stwu_follow";

/// The payload's word 58 when the probe wrote every word.
const DONE: u64 = 0x5050_5369;

/// The probe's loops.
const LOOPS: usize = 11;

/// A loop's body.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Body {
    /// Four times `stwu r5,128(r3); addi r7,r7,1`, then four times
    /// `stwu r5,-128(r3); addi r7,r7,1`.
    Chain,
    /// Eight times `stwx r5,r3,r6; addi r7,r7,1`.
    Index,
    /// `stwu r5,disp(r3); addi r3,r3,-disp`.
    Du,
}

impl Body {
    /// The stores an iteration runs.
    fn stores(self) -> f64 {
        match self {
            Body::Chain | Body::Index => 8.0,
            Body::Du => 1.0,
        }
    }
}

/// Each loop's body and sector offset, in the probe's order.
const PROBE: [(Body, u16); LOOPS] = [
    (Body::Chain, 16),
    (Body::Chain, 29),
    (Body::Chain, 30),
    (Body::Chain, 31),
    (Body::Index, 16),
    (Body::Index, 29),
    (Body::Index, 30),
    (Body::Index, 31),
    (Body::Du, 16),
    (Body::Du, 30),
    (Body::Du, 31),
];

/// One loop of the console's payload.
#[derive(Clone, Copy, Debug)]
struct Console {
    /// The fastest run, in core cycles per iteration.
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
    assert_eq!(p.len(), 472);
    let w: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(w[58], DONE, "the probe wrote every word");
    (0..LOOPS)
        .map(|l| {
            let n = w[40 + l] as f64;
            Console {
                fastest: (w[2 * l] * PPU_CYCLES_PER_TB_TICK) as f64 / n,
                line: w[24 + l],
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
const ITERATIONS: u64 = 128;

/// `addi r7,r7,1`.
const ADDI_Q: u32 = 0x38e7_0001;

/// The words of a loop, and the index of its timed loop's head. r4 holds
/// the count.
fn program(body: Body, offset: u16) -> (Vec<u32>, usize) {
    let mut w = vec![0x7c89_03a6]; // mtctr r4
                                   // No-ops place the head on a 32-byte boundary, as the probe's
                                   // `.p2align 5` does.
    w.resize(8, 0x6000_0000); // nop
    let head = w.len();
    match body {
        Body::Chain => {
            for _ in 0..4 {
                w.extend([0x94a3_0080, ADDI_Q]);
            }
            for _ in 0..4 {
                w.extend([0x94a3_ff80, ADDI_Q]);
            }
        }
        Body::Index => {
            for _ in 0..8 {
                w.extend([0x7ca3_312e, ADDI_Q]);
            }
        }
        Body::Du => {
            let d = u32::from(offset);
            w.extend([
                0x94a3_0000 | d,
                0x3863_0000 | u32::from(offset.wrapping_neg()),
            ]);
        }
    }
    let disp = (head as i64 - w.len() as i64) * 4;
    w.push(0x4200_0000 | (disp as u32 & 0xfffc)); // bdnz head
    (w, head)
}

/// CellGov's core cycles per iteration for loop `l` with its line at `line`.
fn cellgov(l: usize, line: u64) -> f64 {
    let (body, offset) = PROBE[l];
    let (words, head) = program(body, offset);
    let mut mem = GuestMemory::new((line + 0x1_0000) as usize);
    for (i, w) in words.iter().enumerate() {
        let range = ByteRange::new(GuestAddr::new(CODE + 4 * i as u64), 4).expect("range");
        mem.apply_commit(range, &w.to_be_bytes()).expect("mapped");
    }
    let start_p = match body {
        Body::Chain => line + u64::from(offset),
        Body::Index | Body::Du => line,
    };
    let index = match body {
        Body::Index => u64::from(offset),
        Body::Chain | Body::Du => 0,
    };
    let count = 2 * ITERATIONS;
    let head = CODE + 4 * head as u64;
    let exit = CODE + 4 * words.len() as u64;
    let mut rt = Runtime::new(mem, Budget::new(1), usize::MAX);
    let unit = rt.register_unit_with(|id| {
        let mut ppu = PpuExecutionUnit::new(id);
        let state = ppu.state_mut();
        state.pc = CODE;
        state.set_gpr(3, start_p);
        state.set_gpr(4, count);
        state.set_gpr(5, 0x0102_0304_0506_0708);
        state.set_gpr(6, index);
        state.set_gpr(7, 0);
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
/// still agree with it, in cycles per store. The console's fastest run of
/// each loop but loop 4 is within 0.02 cycles of a whole number an
/// iteration. Loop 4, whose stores stay inside one sector, takes 17.22.
const AGREE: f64 = 0.5;

#[test]
fn the_issue_model_times_each_stwu_and_stwx_loop_within_half_a_cycle_a_store_of_the_console() {
    let console = console();
    assert_eq!(console.len(), LOOPS);
    let mut disagree = Vec::new();
    for (l, c) in console.iter().enumerate() {
        let (body, offset) = PROBE[l];
        let model = cellgov(l, line_at(c.line));
        let gap = (model - c.fastest) / body.stores();
        if gap.abs() > AGREE {
            disagree.push(format!(
                "loop {l} ({body:?} at sector offset {offset}): CellGov {model:.3} cycles an \
                 iteration, the console's fastest {:.3}",
                c.fastest,
            ));
        }
    }
    assert!(disagree.is_empty(), "{}", disagree.join("\n"));
}

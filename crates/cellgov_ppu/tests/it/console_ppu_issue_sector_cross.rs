//! CellGov's PPU timing against the `ppu_issue_sector_cross` console
//! captures: integer loads whose bytes cross from one 32-byte L1 sector
//! into the next inside one line. The `ppu_issue_sector_cross_ldbrx`
//! capture adds an `ldbrx` beside an `ldx` at the same offsets, the
//! `ppu_issue_sector_cross_ldux` capture an `ldux` beside an `ldx`, and the
//! `ppu_issue_sector_cross_load_forms` capture an `ld` and an `ldu`. The
//! `ppu_issue_sector_cross_ldu_offsets` capture an `ld` and an `ldu` at the
//! sector offsets that capture did not send an `ldu` to.

use crate::console_ppu_issue_timing::{assert_within_spread_or_residual_labelled, SpreadRow};
use cellgov_core::Runtime;
use cellgov_exec::UnitStatus;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CACHE_LINE_BYTES, PPU_CYCLES_PER_TB_TICK};
use cellgov_time::Budget;

/// The bytes of one node: one line, or two in a wide ring.
const NODE: u64 = PPU_CACHE_LINE_BYTES;
const WIDE_NODE: u64 = 2 * PPU_CACHE_LINE_BYTES;

/// The nodes of a loop's ring.
const NODES: u64 = 64;

/// The load in a loop's body.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Load {
    /// `ld r9,d(r9)`.
    Ld,
    /// `ld r8,d(r9); mr r9,r8`.
    LdMr,
    /// `ldu r8,d(r9); mr r9,r8`.
    LduMr,
    /// `ldx r9,r9,r5`.
    Ldx,
    /// `ldx r8,r9,r5; mr r9,r8`.
    LdxMr,
    /// `ldux r8,r9,r5; mr r9,r8`.
    LduxMr,
    /// `ldbrx r9,r9,r5`, whose ring holds each link little-endian.
    Ldbrx,
    /// `lwzx r9,r9,r5`.
    Lwzx,
    /// `lhzx r8,r9,r5; add r9,r3,r8`.
    Lhzx,
}

impl Load {
    /// The bytes the load reads.
    const fn bytes(self) -> usize {
        match self {
            Load::Ld
            | Load::LdMr
            | Load::LduMr
            | Load::Ldx
            | Load::LdxMr
            | Load::LduxMr
            | Load::Ldbrx => 8,
            Load::Lwzx => 4,
            Load::Lhzx => 2,
        }
    }

    /// The bytes the chase pointer lies past its node's base, so that a
    /// DS-form displacement (a multiple of 4) reaches offset `off`.
    const fn skew(self, off: u16) -> u64 {
        match self {
            Load::Ld | Load::LdMr | Load::LduMr => off as u64 % 4,
            Load::Ldx | Load::LdxMr | Load::LduxMr | Load::Ldbrx | Load::Lwzx | Load::Lhzx => 0,
        }
    }
}

/// Where a probe's payload keeps what the replay reads, in words. The last
/// word is the probe's `done` stamp.
#[derive(Clone, Copy)]
struct Layout {
    /// The payload's length.
    words: usize,
    /// The first loop's slot address.
    slots: usize,
    /// The first loop's iteration count.
    iterations: usize,
}

/// The layout of a probe with 16 loops.
const SIXTEEN_LOOPS: Layout = Layout {
    words: 67,
    slots: 32,
    iterations: 48,
};

/// The layout of a probe with 8 loops.
const EIGHT_LOOPS: Layout = Layout {
    words: 51,
    slots: 16,
    iterations: 32,
};

/// One console capture and the loop indices each test compares.
struct Capture {
    /// The probe whose console capture the row replays.
    probe: &'static str,
    /// The payload's last word when the probe wrote every word.
    done: u64,
    /// Where the payload keeps the slots and the iteration counts.
    layout: Layout,
    /// Each loop's load and offset into the node, in the probe's order.
    loops: &'static [(Load, u16)],
    /// The loops the model times outside the console's window, each with
    /// the signed gap from the fastest run it stays inside, in cycles an
    /// iteration: negative below the window, positive above it.
    residuals: &'static [(usize, f64)],
    /// Each loop whose load crosses a sector, with the loop of the same
    /// load at an offset in one sector.
    cross_pairs: &'static [(usize, usize)],
    /// Each loop whose load ends at its sector's end or is misaligned
    /// inside one sector, with the aligned loop of the same load.
    in_sector_pairs: &'static [(usize, usize)],
    /// The `ldx` loop whose word halves each stay in one sector, when the
    /// probe has one.
    word_split: Option<usize>,
    /// The doubleword loops that pay the byte retry.
    byte_retry: &'static [usize],
    /// The loops whose ring has nodes of two lines.
    wide: &'static [usize],
    /// Pairs of loops that CellGov parts by the console's gap between
    /// their fastest runs.
    gaps: &'static [(usize, usize)],
}

/// The captures, sorted by probe name.
///
/// The `ppu_issue_sector_cross_load_forms` capture has these residuals,
/// which are open work:
/// - Loops 10 and 11 are an `ld` or `ldu` inside one sector whose result
///   an `mr` moves to the next load's base. The console runs the chase in
///   8 cycles an iteration, and the model in 10.
///
/// In the first capture, loops 12, 13 and 15 are an `lhzx` inside one
/// sector whose result an `add` uses to form the next address. The
/// console runs the chase in 8 cycles an iteration, as it runs an `lwzx`
/// chase. The model gives the load's result to the `add` and the `add`'s
/// result to the next load 2 cycles later than that.
///
/// In the `ppu_issue_sector_cross_ldux` capture, loops 0 and 1 are an
/// `ldx` or `ldux` inside one sector whose result an `mr` moves to the
/// next load's base. The console runs the chase in 8 cycles an iteration,
/// and the model in 10.
const CAPTURES: [Capture; 5] = [
    Capture {
        probe: "ppu_issue_sector_cross",
        done: 0x5050_5358,
        layout: SIXTEEN_LOOPS,
        loops: &[
            (Load::Ldx, 80),
            (Load::Ldx, 88),
            (Load::Ldx, 92),
            (Load::Ldx, 89),
            (Load::Ldx, 90),
            (Load::Ldx, 93),
            (Load::Ldx, 95),
            (Load::Lwzx, 80),
            (Load::Lwzx, 90),
            (Load::Lwzx, 94),
            (Load::Lwzx, 93),
            (Load::Lwzx, 95),
            (Load::Lhzx, 80),
            (Load::Lhzx, 94),
            (Load::Lhzx, 95),
            (Load::Lhzx, 93),
        ],
        residuals: &[(12, 2.5), (13, 2.5), (15, 2.5)],
        cross_pairs: &[
            (2, 0),
            (3, 0),
            (4, 0),
            (5, 0),
            (6, 0),
            (9, 7),
            (10, 7),
            (11, 7),
            (14, 12),
        ],
        in_sector_pairs: &[(1, 0), (8, 7), (13, 12), (15, 12)],
        word_split: Some(2),
        byte_retry: &[3, 4, 5, 6],
        wide: &[],
        gaps: &[(3, 2), (4, 2), (5, 2), (6, 2)],
    },
    Capture {
        probe: "ppu_issue_sector_cross_ldbrx",
        done: 0x5050_5362,
        layout: SIXTEEN_LOOPS,
        loops: &[
            (Load::Ldbrx, 80),
            (Load::Ldbrx, 88),
            (Load::Ldbrx, 92),
            (Load::Ldbrx, 89),
            (Load::Ldbrx, 90),
            (Load::Ldbrx, 93),
            (Load::Ldbrx, 95),
            (Load::Ldx, 80),
            (Load::Ldx, 92),
            (Load::Ldx, 89),
        ],
        residuals: &[],
        cross_pairs: &[(2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (8, 7), (9, 7)],
        in_sector_pairs: &[(1, 0)],
        word_split: Some(8),
        byte_retry: &[2, 3, 4, 5, 6, 9],
        wide: &[],
        gaps: &[(2, 8), (9, 8)],
    },
    Capture {
        probe: "ppu_issue_sector_cross_ldu_offsets",
        done: 0x5050_5355,
        layout: SIXTEEN_LOOPS,
        loops: &[
            (Load::LdMr, 90),
            (Load::LduMr, 90),
            (Load::LdMr, 91),
            (Load::LduMr, 91),
            (Load::LdMr, 93),
            (Load::LduMr, 93),
            (Load::LdMr, 94),
            (Load::LduMr, 94),
            (Load::LdMr, 95),
            (Load::LduMr, 95),
        ],
        residuals: &[],
        cross_pairs: &[],
        in_sector_pairs: &[],
        word_split: None,
        byte_retry: &[],
        wide: &[],
        gaps: &[(1, 0), (3, 2), (5, 4), (7, 6), (9, 8)],
    },
    Capture {
        probe: "ppu_issue_sector_cross_ldux",
        done: 0x5050_5358,
        layout: EIGHT_LOOPS,
        loops: &[
            (Load::LdxMr, 80),
            (Load::LduxMr, 80),
            (Load::LdxMr, 92),
            (Load::LduxMr, 92),
            (Load::LdxMr, 89),
            (Load::LduxMr, 89),
            (Load::LdxMr, 93),
            (Load::LduxMr, 93),
        ],
        residuals: &[(0, 2.5), (1, 2.5)],
        cross_pairs: &[(2, 0), (3, 1), (4, 0), (5, 1), (6, 0), (7, 1)],
        in_sector_pairs: &[],
        word_split: Some(2),
        byte_retry: &[4, 5, 6, 7],
        wide: &[],
        gaps: &[(2, 3), (4, 5), (6, 7), (4, 2), (5, 3), (6, 2), (7, 3)],
    },
    Capture {
        probe: "ppu_issue_sector_cross_load_forms",
        done: 0x5050_534c,
        layout: SIXTEEN_LOOPS,
        loops: &[
            (Load::Ld, 80),
            (Load::Ldx, 80),
            (Load::Ld, 92),
            (Load::Ldx, 92),
            (Load::Ld, 89),
            (Load::Ldx, 89),
            (Load::Ld, 93),
            (Load::Ldx, 93),
            (Load::Ld, 92),
            (Load::Ldx, 92),
            (Load::LdMr, 80),
            (Load::LduMr, 80),
            (Load::LdMr, 92),
            (Load::LduMr, 92),
            (Load::LdMr, 89),
            (Load::LduMr, 89),
        ],
        residuals: &[(10, 2.5), (11, 2.5)],
        cross_pairs: &[
            (2, 0),
            (3, 1),
            (4, 0),
            (5, 1),
            (6, 0),
            (7, 1),
            (8, 0),
            (9, 1),
            (12, 10),
            (13, 11),
            (14, 10),
            (15, 11),
        ],
        in_sector_pairs: &[],
        word_split: Some(3),
        byte_retry: &[4, 5, 6, 7, 14, 15],
        wide: &[8, 9],
        gaps: &[
            (3, 2),
            (4, 2),
            (5, 4),
            (6, 2),
            (7, 6),
            (9, 8),
            (13, 12),
            (14, 12),
            (15, 14),
        ],
    },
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
    /// The effective address of the loop's slot.
    slot: u64,
}

/// The console's loops.
fn console(capture: &Capture) -> Vec<Console> {
    let path = cellgov_micro_suite::required_capture!(capture.probe, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    let layout = capture.layout;
    assert_eq!(p.len(), 8 * layout.words);
    let w: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(
        w[layout.words - 1],
        capture.done,
        "{}: the probe wrote every word",
        capture.probe
    );
    (0..capture.loops.len())
        .map(|l| {
            let n = w[layout.iterations + l] as f64;
            let per = |ticks: u64| (ticks * PPU_CYCLES_PER_TB_TICK) as f64 / n;
            Console {
                fastest: per(w[2 * l]),
                slowest: per(w[2 * l + 1]),
                tick: per(1),
                slot: w[layout.slots + l],
            }
        })
        .collect()
}

/// Where the replay places its code.
const CODE: u64 = 0x1000;

/// Where the replay places a slot: the console's slot at the same place
/// in a 64 KB span, which keeps its L1 sets.
fn slot_at(console_slot: u64) -> u64 {
    0x10_0000 + console_slot % 0x1_0000
}

/// Iterations the replay times. It runs as many before them, which leave
/// the ring in the L1 as the probe's earlier runs do.
const ITERATIONS: u64 = 512;

/// The words of a loop at offset `off`, and the index of its timed loop's
/// head. r3 holds the slot plus the load's skew, r4 the count and r5 the
/// offset.
fn program(load: Load, off: u16) -> (Vec<u32>, usize) {
    let mut w = vec![0x7c69_1b78, 0x7c89_03a6]; // mr r9,r3; mtctr r4
    let head = w.len();
    let d = u32::from(off) - load.skew(off) as u32;
    match load {
        Load::Ld => w.push(0xe929_0000 | d),
        Load::LdMr => w.extend([0xe909_0000 | d, 0x7d09_4378]),
        Load::LduMr => w.extend([0xe909_0001 | d, 0x7d09_4378]),
        Load::Ldx => w.push(0x7d29_282a),
        Load::LdxMr => w.extend([0x7d09_282a, 0x7d09_4378]),
        Load::LduxMr => w.extend([0x7d09_286a, 0x7d09_4378]),
        Load::Ldbrx => w.push(0x7d29_2c28),
        Load::Lwzx => w.push(0x7d29_282e),
        Load::Lhzx => w.extend([0x7d09_2a2e, 0x7d23_4214]),
    }
    let disp = (head as i64 - w.len() as i64) * 4;
    w.push(0x4200_0000 | (disp as u32 & 0xfffc)); // bdnz head
    (w, head)
}

/// Writes the ring of `load` at `slot`, with nodes of `node` bytes: each
/// node holds, at `at`, the next node's address plus the load's skew, or
/// for a halfword its offset from the slot.
fn link_ring(mem: &mut GuestMemory, slot: u64, node: u64, at: u16, load: Load) {
    let bytes = load.bytes();
    for i in 0..NODES {
        let next = (i + 1) % NODES * node;
        let link = if bytes == 2 {
            next
        } else {
            slot + next + load.skew(at)
        };
        let data = if load == Load::Ldbrx {
            link.to_le_bytes()
        } else {
            link.to_be_bytes()
        };
        let range = ByteRange::new(
            GuestAddr::new(slot + i * node + u64::from(at)),
            bytes as u64,
        )
        .expect("range");
        mem.apply_commit(range, &data[8 - bytes..]).expect("mapped");
    }
}

/// CellGov's core cycles an iteration for loop `l` of `capture` with its
/// slot at `slot`.
fn cellgov(capture: &Capture, l: usize, slot: u64) -> f64 {
    let (load, off) = capture.loops[l];
    let (words, head) = program(load, off);
    let mut mem = GuestMemory::new((slot + 0x1_0000) as usize);
    for (i, w) in words.iter().enumerate() {
        let range = ByteRange::new(GuestAddr::new(CODE + 4 * i as u64), 4).expect("range");
        mem.apply_commit(range, &w.to_be_bytes()).expect("mapped");
    }
    let node = if capture.wide.contains(&l) {
        WIDE_NODE
    } else {
        NODE
    };
    link_ring(&mut mem, slot, node, off, load);
    let count = 2 * ITERATIONS;
    let head = CODE + 4 * head as u64;
    let exit = CODE + 4 * words.len() as u64;
    let mut rt = Runtime::new(mem, Budget::new(1), usize::MAX);
    let unit = rt.register_unit_with(|id| {
        let mut ppu = PpuExecutionUnit::new(id);
        let state = ppu.state_mut();
        state.pc = CODE;
        state.set_gpr(3, slot + load.skew(off));
        state.set_gpr(4, count);
        state.set_gpr(5, u64::from(off));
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
        .map(|(l, c)| (cellgov(capture, l, slot_at(c.slot)), c))
        .collect()
}

/// CellGov's and the console's fastest cycles an iteration of each loop,
/// each with the name of who took them.
fn sides(rows: &[(f64, Console)]) -> [(&'static str, Vec<f64>); 2] {
    [
        ("CellGov", rows.iter().map(|r| r.0).collect()),
        ("console", rows.iter().map(|r| r.1.fastest).collect()),
    ]
}

#[test]
fn the_issue_model_times_each_sector_cross_loop_within_the_console_s_spread() {
    for capture in &CAPTURES {
        let rows = rows(capture);
        let spread: Vec<SpreadRow> = rows
            .iter()
            .enumerate()
            .map(|(l, (cellgov, c))| (l, *cellgov, c.fastest, c.slowest - c.fastest, c.tick))
            .collect();
        assert_within_spread_or_residual_labelled(&spread, capture.residuals, |l| {
            let (load, off) = capture.loops[l];
            format!("{}: loop {l} ({load:?} at {off})", capture.probe)
        });
    }
}

/// The spread check alone cannot pin these gaps, because some of the
/// console's spreads are wider than a gap.
#[test]
fn the_issue_model_parts_each_load_pair_by_the_console_s_gap() {
    for capture in &CAPTURES {
        let rows = rows(capture);
        let [(_, cellgov), (_, console)] = sides(&rows);
        assert!(!capture.gaps.is_empty(), "{}", capture.probe);
        for &(a, b) in capture.gaps {
            let model = cellgov[a] - cellgov[b];
            let real = console[a] - console[b];
            assert!(
                (model - real).abs() < 0.5,
                "{}: loop {a} less loop {b} is {model:.2} cycles in CellGov and {real:.2} \
                 on the console",
                capture.probe,
            );
        }
    }
}

#[test]
fn a_load_pays_the_split_only_when_its_bytes_cross_a_sector() {
    for capture in &CAPTURES {
        let rows = rows(capture);
        for (who, cycles) in sides(&rows) {
            for &(inside, aligned) in capture.in_sector_pairs {
                let spread = rows[aligned].1.slowest - rows[aligned].1.fastest;
                assert!(
                    (cycles[inside] - cycles[aligned]).abs() <= spread,
                    "{} {who}: loop {inside} at {:.2} cycles, aligned loop {aligned} at {:.2}",
                    capture.probe,
                    cycles[inside],
                    cycles[aligned],
                );
            }
            for &(across, aligned) in capture.cross_pairs {
                assert!(
                    cycles[across] > 4.0 * cycles[aligned],
                    "{} {who}: loop {across} at {:.2} cycles pays the split over loop \
                     {aligned} at {:.2}",
                    capture.probe,
                    cycles[across],
                    cycles[aligned],
                );
            }
        }
    }
}

#[test]
fn a_doubleword_split_by_byte_pays_the_byte_retry() {
    for capture in &CAPTURES {
        let Some(word_split) = capture.word_split else {
            assert!(capture.byte_retry.is_empty(), "{}", capture.probe);
            continue;
        };
        let rows = rows(capture);
        let (load, off) = capture.loops[word_split];
        assert!(
            matches!(load, Load::Ldx | Load::LdxMr) && off == 92,
            "{}: loop {word_split} is {load:?} at {off}",
            capture.probe
        );
        for (who, cycles) in sides(&rows) {
            for &retry in capture.byte_retry {
                assert!(
                    cycles[retry] > cycles[word_split] + 10.0,
                    "{} {who}: loop {retry} at {:.2} cycles, the word split of loop \
                     {word_split} at {:.2}",
                    capture.probe,
                    cycles[retry],
                    cycles[word_split],
                );
            }
        }
    }
}

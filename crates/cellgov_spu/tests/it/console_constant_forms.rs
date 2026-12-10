//! CellGov's SPU constant-formation forms (ilh, ilhu, il, ila, iohl,
//! fsmbi) and insertion-control forms (cbd to cdx) against the console
//! captures of two microtests. Each record holds the instruction word
//! that ran, its input quadwords, and the console's 128-bit result.

use cellgov_event::UnitId;
use cellgov_spu::exec::{execute, SpuStepOutcome};
use cellgov_spu::state::SpuState;

use crate::support::words;

/// The header words before the first record.
const HEADER_WORDS: usize = 32;

/// The quadword the insertion-control probe loads into RT before each
/// case (`CGOV_POISON` in its `spu/cases.h`); no byte of it is a
/// shuffle control byte a created mask holds.
const INSERT_RT_POISON: [u32; 4] = [0xa1a2_a3a4, 0xb1b2_b3b4, 0xc1c2_c3c4, 0xd1d2_d3d4];

/// How a probe's records place their inputs.
#[derive(Clone, Copy)]
enum Layout {
    /// 12 words: the instruction word, the case ordinal and two zero
    /// words, then the RT input and the result quadwords.
    Constant,
    /// 16 words: the instruction word, the case ordinal and two zero
    /// words, then the RA input, the RB input and the result quadwords.
    Insert,
}

impl Layout {
    fn record_words(self) -> usize {
        match self {
            Layout::Constant => 12,
            Layout::Insert => 16,
        }
    }
}

fn quad(w: &[u32]) -> [u8; 16] {
    let mut bytes = [0; 16];
    for (chunk, word) in bytes.chunks_mut(4).zip(w) {
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    bytes
}

/// Every record of `probe` whose CellGov result differs from the
/// console's.
///
/// The probes let the compiler choose the registers, so the replay
/// loads each input into the register that the instruction word's own
/// field names. A d-form's RB field is part of its I7 immediate; the
/// replay loads RB, then RT, then RA, so RA always holds its input.
///
/// # Panics
///
/// Panics when the probe has no capture under the reference profile,
/// when the capture records a failed PPU step, or when it does not hold
/// `cases` records of the expected size.
fn differences(probe: &str, layout: Layout, cases: usize) -> Vec<String> {
    let w =
        words(probe).unwrap_or_else(|| panic!("{probe}: no capture under the reference profile"));
    let record_words = layout.record_words();
    assert_eq!(
        w[0], 0,
        "{probe}: PPU step {} failed with {:#x}",
        w[0], w[1]
    );
    assert_eq!(w[2] as usize, cases, "{probe}: case count");
    assert_eq!(w[3] as usize, record_words * 4, "{probe}: record bytes");
    assert_eq!(w[4] as usize, HEADER_WORDS * 4, "{probe}: header bytes");
    assert_eq!(
        w.len(),
        HEADER_WORDS + cases * record_words,
        "{probe}: frame"
    );

    let mut state = SpuState::new();
    let mut out = Vec::new();
    for (n, rec) in w[HEADER_WORDS..].chunks(record_words).enumerate() {
        let raw = rec[0];
        let field = |shift: u32| ((raw >> shift) & 0x7f) as usize;
        let (rt, ra, rb) = (field(0), field(7), field(14));
        assert_eq!(rec[1] as usize, n, "{probe}: ordinal of record {n}");
        let console = match layout {
            Layout::Constant => {
                state.set_reg(rt, quad(&rec[4..8]));
                quad(&rec[8..12])
            }
            Layout::Insert => {
                // [SPU-ISA p:40 s:3 Cbd] the form sets all of RT and reads none of it; RT starts
                // at the probe's poison, so an unwritten slot cannot keep the last case's result.
                state.set_reg(rb, quad(&rec[8..12]));
                state.set_reg(rt, quad(&INSERT_RT_POISON));
                state.set_reg(ra, quad(&rec[4..8]));
                quad(&rec[12..16])
            }
        };
        let Ok(insn) = cellgov_spu::decode::decode(raw) else {
            out.push(format!("case {n}: word {raw:08x} does not decode"));
            continue;
        };
        let outcome = execute(&insn, &mut state, UnitId::new(0));
        if outcome != SpuStepOutcome::Continue {
            out.push(format!("case {n}: word {raw:08x} ends with {outcome:?}"));
            continue;
        }
        if state.regs[rt] != console {
            out.push(format!(
                "case {n}: word {raw:08x} inputs {:08x?}: console {console:02x?}, CellGov {:02x?}",
                &rec[4..record_words - 4],
                state.regs[rt]
            ));
        }
    }
    out
}

/// One row per probe: its capture name, its record layout and its
/// record count, sorted by capture name.
const PROBES: &[(&str, Layout, usize)] = &[
    ("spu_constant_forms", Layout::Constant, 285),
    ("spu_insert_control_forms", Layout::Insert, 2584),
];

#[test]
fn constant_and_insert_control_forms_match_the_console() {
    for (probe, layout, cases) in PROBES {
        let diffs = differences(probe, *layout, *cases);
        assert!(
            diffs.is_empty(),
            "{probe}: {} differences:\n{}",
            diffs.len(),
            diffs.join("\n")
        );
    }
}

//! CellGov's SPU single-precision, double-precision and conversion
//! forms against the console captures of seven microtests. Each record
//! holds the instruction word that ran, its input quadwords, and the
//! console's 128-bit result.

use cellgov_event::UnitId;
use cellgov_spu::exec::{execute, SpuStepOutcome};
use cellgov_spu::state::SpuState;

use crate::support::words;

/// The header words before the first record.
const HEADER_WORDS: usize = 32;
/// The words of one record: the instruction word, the case index, the
/// tag and a zero word, then the RA, RB and third input quadwords and
/// the result quadword.
const RECORD_WORDS: usize = 20;

fn quad(w: &[u32]) -> [u8; 16] {
    let mut bytes = [0; 16];
    for (chunk, word) in bytes.chunks_mut(4).zip(w) {
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    bytes
}

/// The register fields of `raw`: the result register, RA, RB, and the
/// register that the record's third input quadword loads.
///
/// The RRR forms (opcode 0xD to 0xF in the high four bits: fnms, fma,
/// fms) read the third input from RC. Every other form reads it from RT:
/// the double fused forms take their addend there, and the other forms
/// ignore it. An immediate form's RB field is part of its immediate; the
/// replay loads it before RA, so RA always holds its input.
fn fields(raw: u32) -> (usize, usize, usize, usize) {
    let field = |shift: u32| ((raw >> shift) & 0x7f) as usize;
    if matches!(raw >> 28, 0xd..=0xf) {
        (field(21), field(7), field(14), field(0))
    } else {
        (field(0), field(7), field(14), field(0))
    }
}

/// Every record of `probe` whose CellGov result differs from the
/// console's.
///
/// # Panics
///
/// Panics when the probe has no capture under the reference profile,
/// when the capture records a failed PPU step, or when it does not hold
/// `cases` complete records of the expected size.
fn differences(probe: &str, cases: usize) -> Vec<String> {
    let w =
        words(probe).unwrap_or_else(|| panic!("{probe}: no capture under the reference profile"));
    assert_eq!(
        w[0], 0,
        "{probe}: PPU step {} failed with {:#x}",
        w[0], w[1]
    );
    assert_eq!(w[2] as usize, RECORD_WORDS * 4, "{probe}: record bytes");
    assert_eq!(w[3] as usize, cases, "{probe}: case count");
    assert_eq!(w[16] as usize, cases, "{probe}: records the SPU wrote");
    assert_eq!(w[18], 1, "{probe}: the SPU ran its whole table");
    assert_eq!(
        w.len(),
        HEADER_WORDS + cases * RECORD_WORDS,
        "{probe}: frame"
    );

    let mut state = SpuState::new();
    let mut out = Vec::new();
    for (n, rec) in w[HEADER_WORDS..].chunks(RECORD_WORDS).enumerate() {
        let raw = rec[0];
        let (rt, ra, rb, third) = fields(raw);
        state.set_reg(third, quad(&rec[12..16]));
        state.set_reg(rb, quad(&rec[8..12]));
        state.set_reg(ra, quad(&rec[4..8]));
        let console = quad(&rec[16..20]);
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
                "case {n}: word {raw:08x} RA {:08x?} RB {:08x?} third {:08x?}: console {:08x?}, CellGov {:02x?}",
                &rec[4..8],
                &rec[8..12],
                &rec[12..16],
                &rec[16..20],
                state.regs[rt]
            ));
        }
    }
    out
}

/// One row per probe: its capture name and its record count, sorted by
/// capture name.
const PROBES: &[(&str, usize)] = &[
    ("spu_double_fused_add", 2310),
    ("spu_double_fused_sub", 2310),
    ("spu_double_pair_forms", 642),
    ("spu_float_convert_forms", 720),
    ("spu_float_estimate_forms", 888),
    ("spu_float_fused_forms", 2406),
    ("spu_float_pair_forms", 724),
];

#[test]
fn float_forms_match_the_console() {
    for (probe, cases) in PROBES {
        let diffs = differences(probe, *cases);
        assert!(
            diffs.is_empty(),
            "{probe}: {} differences:\n{}",
            diffs.len(),
            diffs.join("\n")
        );
    }
}

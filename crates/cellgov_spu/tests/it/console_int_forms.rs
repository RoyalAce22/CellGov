//! CellGov's SPU integer, logical, shift, rotate and compare forms
//! against the console captures of eight microtests. Each record holds
//! the instruction word that ran, its RA, RB, RC and RT inputs, and the
//! console's 128-bit result.

use cellgov_event::UnitId;
use cellgov_spu::exec::{execute, SpuStepOutcome};
use cellgov_spu::state::SpuState;

use crate::support::words;

/// The header words before the first record.
const HEADER_WORDS: usize = 16;
/// The words of one record: the instruction word, three zero words,
/// then the RA, RB, RC, RT input and result quadwords.
const RECORD_WORDS: usize = 24;
/// The registers that the probes pin in every instruction word.
const RA: usize = 70;
const RB: usize = 71;
const RC: usize = 72;
const RT: usize = 73;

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
/// # Panics
///
/// Panics when the probe has no capture under the reference profile,
/// when the capture records a failed PPU step, or when it does not hold
/// `cases` records of the expected size.
fn differences(probe: &str, cases: usize) -> Vec<String> {
    let w =
        words(probe).unwrap_or_else(|| panic!("{probe}: no capture under the reference profile"));
    assert_eq!(
        w[0], 0,
        "{probe}: PPU step {} failed with {:#x}",
        w[0], w[1]
    );
    assert_eq!(w[12] as usize, cases, "{probe}: case count");
    assert_eq!(w[13] as usize, RECORD_WORDS * 4, "{probe}: record bytes");
    assert_eq!(
        w.len(),
        HEADER_WORDS + cases * RECORD_WORDS,
        "{probe}: frame"
    );

    let mut state = SpuState::new();
    let mut out = Vec::new();
    for (n, rec) in w[HEADER_WORDS..].chunks(RECORD_WORDS).enumerate() {
        let raw = rec[0];
        state.set_reg(RA, quad(&rec[4..8]));
        state.set_reg(RB, quad(&rec[8..12]));
        state.set_reg(RC, quad(&rec[12..16]));
        state.set_reg(RT, quad(&rec[16..20]));
        let console = quad(&rec[20..24]);
        let Ok(insn) = cellgov_spu::decode::decode(raw) else {
            out.push(format!("case {n}: word {raw:08x} does not decode"));
            continue;
        };
        let outcome = execute(&insn, &mut state, UnitId::new(0));
        if outcome != SpuStepOutcome::Continue {
            out.push(format!("case {n}: word {raw:08x} ends with {outcome:?}"));
            continue;
        }
        if state.regs[RT] != console {
            out.push(format!(
                "case {n}: word {raw:08x} RA {:08x?} RB {:08x?} RC {:08x?} RT {:08x?}: console {:08x?}, CellGov {:02x?}",
                &rec[4..8],
                &rec[8..12],
                &rec[12..16],
                &rec[16..20],
                &rec[20..24],
                state.regs[RT]
            ));
        }
    }
    out
}

/// One row per probe: its capture name and its record count, sorted by
/// capture name.
const PROBES: &[(&str, usize)] = &[
    ("spu_int_add_forms", 1024),
    ("spu_int_carry_forms", 2480),
    ("spu_int_compare_forms", 2448),
    ("spu_int_multiply_forms", 3072),
    ("spu_lane_bit_forms", 1411),
    ("spu_logical_forms", 2036),
    ("spu_shift_left_rotate", 1752),
    ("spu_shift_right_forms", 1840),
];

#[test]
fn int_forms_match_the_console() {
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

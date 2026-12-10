//! CellGov's fixed-point instructions against the fixed-point console
//! captures, case by case through the differential harness: the
//! arithmetic, the logic and compares, the rotates and shifts, the
//! traps on conditions that do not hold, and the seven family sweeps
//! (add and subtract, multiply and divide, compare, logical and sign
//! extension, rotate by an immediate, rotate by a register, shift).

use crate::console_cases::assert_probe_matches;

/// Each probe and its case count, sorted by probe name.
const PROBES: [(&str, usize); 12] = [
    ("ppu_add_subtract_sweep", 1666),
    ("ppu_eqv_orc_zero_record", 64),
    ("ppu_fixed_point_arith", 1426),
    ("ppu_fixed_point_logic", 920),
    ("ppu_fixed_point_rotate", 1346),
    ("ppu_fixed_point_trap_quiet", 122),
    ("ppu_int_compare_sweep", 1392),
    ("ppu_logical_extend_sweep", 1818),
    ("ppu_multiply_divide_sweep", 1530),
    ("ppu_rotate_immediate_sweep", 1872),
    ("ppu_rotate_register_sweep", 1404),
    ("ppu_shift_sweep", 1242),
];

#[test]
fn every_fixed_point_case_matches_the_console_on_both_runs() {
    for (probe, count) in PROBES {
        assert_probe_matches(probe, count);
    }
}

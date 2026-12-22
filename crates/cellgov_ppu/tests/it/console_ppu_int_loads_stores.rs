//! Replays aligned and misaligned integer memory accesses against console captures.

use crate::console_cases::assert_probe_matches;

const PROBES: [(&str, usize); 3] = [
    ("ppu_int_loads", 194),
    ("ppu_int_stores", 280),
    ("ppu_int_misaligned", 208),
];

#[test]
fn every_integer_load_and_store_case_matches_the_console_on_both_runs() {
    for (probe, count) in PROBES {
        assert_probe_matches(probe, count);
    }
}

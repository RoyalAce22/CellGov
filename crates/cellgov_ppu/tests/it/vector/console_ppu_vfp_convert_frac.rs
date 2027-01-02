//! CellGov's vctsxs and vctuxs against the `ppu_vfp_convert_frac`
//! console capture: negative products that truncate to zero, where SAT
//! answers whether vctuxs saturates a product in (-1, 0).

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vfp_convert_frac";

#[test]
fn a_product_in_minus_one_to_zero_matches_the_console() {
    assert_probe_matches(PROBE, 20);
}

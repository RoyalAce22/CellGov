//! The GPU's memory in the real address space of a kernel run.

use cellgov_lv1::GPU_LV1_AREA_BASE;
use cellgov_ps3_abi::lv1::gpu::{GPU_KEPT_AREA_REAL, GPU_REGISTER_AREA_REAL};

use super::*;

#[test]
fn a_4_93_run_holds_the_driver_info_and_the_reports_and_stops_at_a_gpu_register() {
    let rm_size = real_mode_size("4.93").expect("the 4.93 real mode size");
    let mem = real_mode_memory(rm_size, "4.93").expect("the 4.93 real address space");
    for stored in [GPU_LV1_AREA_BASE, GPU_KEPT_AREA_REAL] {
        assert!(mem.holds(stored, 0x1000), "{stored:#x}");
    }
    assert!(mem.is_unmodelled(GPU_REGISTER_AREA_REAL));
}

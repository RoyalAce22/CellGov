//! Holds the count of regions that `gpu_open` maps to the region
//! addresses that the reference console gave the kernel's boot.
//!
//! The boot opens the GPU between its last MMIO mapping and its first
//! type 0 `construct_logical_spe` call, and the captures of the two give
//! the region counter on each side.
//!
//! Facts: `lv1.gpu.4_93_kernel_s_calls_of_gpu_open.5`,
//! `lv1.gpu.4_93_kernel_s_calls_of_gpu_open.6`,
//! `lv1.device_bus.mmio_address_function.9`,
//! `lv1.spe.type_0_boot_area_counters`.

use super::tests::open_call;
use super::*;
use crate::Hypervisor;
use cellgov_ps3_abi::lv1::device_bus::GAME_OS_MMIO_MAPPINGS;
use cellgov_ps3_abi::lv1::memory::REGION_SIZE_EXP_SHIFT;
use cellgov_ps3_abi::lv1::spe::LOGICAL_SPE_TYPE_0_CAPTURE;

/// The counter value of the region at `address`. The size exponent is in
/// the high bits, and the counter value lies above the exponent's bits.
fn counter_of(address: u64) -> u64 {
    let exp = address >> REGION_SIZE_EXP_SHIFT;
    (address & ((1 << REGION_SIZE_EXP_SHIFT) - 1)) >> exp
}

/// The address of the area of the boot's first type 0 SPE.
fn first_type_0_area() -> u64 {
    let path =
        cellgov_micro_suite::required_peek!(LOGICAL_SPE_TYPE_0_CAPTURE, "type_0_objects.tsv");
    let text = std::fs::read_to_string(&path).expect("the capture's rows");
    let row: Vec<_> = text
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .find(|row| row[1] == "spe_0_area")
        .expect("a row for spe_0_area");
    assert_eq!(row[3..5], ["2", "yes"], "both reads agree");
    u64::from_str_radix(row[5].trim_start_matches("0x"), 16).expect("a hexadecimal value")
}

#[test]
fn the_boots_open_takes_each_counter_value_up_to_the_first_type_0_area() {
    let last_mapping = GAME_OS_MMIO_MAPPINGS.last().expect("a boot mapping");
    let mut hv = Hypervisor::new();
    hv.set_firmware(last_mapping.firmware);
    let taken = MemoryChange::CounterTaken(counter_of(last_mapping.lpar_address));
    hv.apply_change_unchecked(taken.into());
    hv.dispatch(&open_call(0));
    assert!(hv.groups().gpu().regions().is_some());
    assert_eq!(
        hv.groups().memory().regions().next_counter(),
        Some(counter_of(first_type_0_area()))
    );
}

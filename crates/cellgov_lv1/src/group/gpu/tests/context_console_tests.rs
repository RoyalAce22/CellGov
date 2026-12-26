//! Holds `gpu_context_allocate` to the context records of the 4.93 kernel
//! in [`GPU_CONTEXT_CAPTURE`].
//!
//! The first record is a live context. The second is a freed one, whose
//! outputs the kernel leaves in the record.
//!
//! Facts: `topic:lv1.gpu.4_93_kernel_s_context_record`.

use super::tests::request;
use super::*;
use crate::{Hypervisor, MemoryChange};
use cellgov_ps3_abi::lv1::call::{GPU_MEMORY_ALLOCATE, GPU_OPEN};
use cellgov_ps3_abi::lv1::device_bus::GAME_OS_MMIO_MAPPINGS;
use cellgov_ps3_abi::lv1::gpu::GPU_CONTEXT_CAPTURE;
use cellgov_ps3_abi::lv1::memory::REGION_SIZE_EXP_SHIFT;

/// The bytes of one record of the kernel's table.
const RECORD_BYTES: u64 = 1168;

/// The address of the kernel's table
/// [OFW-4.93 lv2_kernel a:0x800000000034C358].
const TABLE: u64 = 0x8000_0000_0040_A370;

/// The captured doublewords by address.
fn captured() -> BTreeMap<u64, u64> {
    let hex = |cell: &str| {
        u64::from_str_radix(cell.trim_start_matches("0x"), 16).expect("a hexadecimal cell")
    };
    let path = cellgov_micro_suite::required_peek!(GPU_CONTEXT_CAPTURE, "contexts.tsv");
    let text = std::fs::read_to_string(&path).expect("the capture's rows");
    text.lines()
        .skip(1)
        .map(|line| {
            let row: Vec<_> = line.split('\t').collect();
            assert_eq!(row[1..3], ["2", "yes"], "both reads agree: {line}");
            (hex(row[0]), hex(row[3]))
        })
        .collect()
}

/// The hypervisor of a 4.93 boot with the GPU open and the first memory
/// allocation. The open takes the counter values after the boot's last
/// MMIO mapping.
fn boot_with_gpu_memory() -> Hypervisor {
    let last_mapping = GAME_OS_MMIO_MAPPINGS.last().expect("a boot mapping");
    let exp = last_mapping.lpar_address >> REGION_SIZE_EXP_SHIFT;
    let low = last_mapping.lpar_address & ((1 << REGION_SIZE_EXP_SHIFT) - 1);
    let mut hv = Hypervisor::new();
    hv.set_firmware(last_mapping.firmware);
    hv.apply_change_unchecked(MemoryChange::CounterTaken(low >> exp).into());
    hv.dispatch(&request(GPU_OPEN, 0, 0));
    hv.dispatch(&request(GPU_MEMORY_ALLOCATE, 0x10_0000, 0));
    hv
}

#[test]
fn the_first_two_contexts_get_the_outputs_that_the_console_gave_the_kernel() {
    let words = captured();
    let mut hv = boot_with_gpu_memory();
    // The free of the second record cleared its memory handle, so both calls
    // take the handle of the first one
    // [OFW-4.93 lv2_kernel a:0x80000000000EB8B0-0x80000000000EB8B8].
    let memory = words[&(TABLE + 8)] >> 32;
    for record in [TABLE, TABLE + RECORD_BYTES] {
        let word = |offset: u64| words[&(record + offset)];
        let call = request(GPU_CONTEXT_ALLOCATE, memory, word(16));
        let HypercallDisposition::Answered(answer) = hv.dispatch(&call) else {
            panic!("not answered: {record:#x}");
        };
        let console = [
            word(0) & 0xFFFF_FFFF,
            word(24),
            word(40),
            word(56),
            word(72),
        ];
        let outputs = answer.outputs().expect("a table answer");
        assert_eq!((answer.r3, &outputs[..5]), (0, &console[..]), "{record:#x}");
    }
}

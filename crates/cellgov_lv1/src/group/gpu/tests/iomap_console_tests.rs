//! Holds `gpu_context_iomap` to the I/O map that the 4.93 kernel keeps in
//! the live GPU context record of [`GPU_CONTEXT_CAPTURE`].
//!
//! The kernel fills the entry of a page only after lv1 returned 0 for the
//! call that maps the page.
//!
//! Facts: `topic:lv1.gpu.4_93_kernel_s_calls_of_gpu_context_iomap`.

use super::tests::request;
use super::*;
use crate::Hypervisor;
use cellgov_ps3_abi::lv1::call::{
    ALLOCATE_MEMORY, GPU_CONTEXT_ALLOCATE, GPU_MEMORY_ALLOCATE, GPU_OPEN,
};
use cellgov_ps3_abi::lv1::gpu::GPU_CONTEXT_CAPTURE;

/// The address of the kernel's table of context records
/// [OFW-4.93 lv2_kernel a:0x800000000034C358].
const TABLE: u64 = 0x8000_0000_0040_A370;

/// The bytes of one record
/// [OFW-4.93 lv2_kernel a:0x80000000000EBDA0-0x80000000000EBDBC].
const RECORD_BYTES: u64 = 1168;

/// The system mode of the captured record `record`, at +16. Record 0 is
/// the live context, and record 1 is a freed one.
pub(super) fn captured_mode(record: u64) -> u64 {
    let path = cellgov_micro_suite::required_peek!(GPU_CONTEXT_CAPTURE, "contexts.tsv");
    let text = std::fs::read_to_string(&path).expect("the capture's rows");
    let address = format!("{:#018x}", TABLE + record * RECORD_BYTES + 16);
    let row: Vec<_> = text
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .find(|row| row[0] == address)
        .expect("the record's mode");
    assert_eq!(row[1..3], ["2", "yes"], "both reads agree: {address}");
    u64::from_str_radix(row[3].trim_start_matches("0x"), 16).expect("a hexadecimal cell")
}

/// The offset in the I/O window of each page that the live record maps.
fn captured_offsets() -> Vec<u64> {
    let path = cellgov_micro_suite::required_peek!(GPU_CONTEXT_CAPTURE, "io_map.tsv");
    let text = std::fs::read_to_string(&path).expect("the capture's rows");
    let entries: Vec<u16> = text
        .lines()
        .skip(1)
        .flat_map(|line| {
            let row: Vec<_> = line.split('\t').collect();
            assert_eq!(row[1..3], ["2", "yes"], "both reads agree: {line}");
            let word = u64::from_str_radix(row[3].trim_start_matches("0x"), 16)
                .expect("a hexadecimal cell");
            [48, 32, 16, 0].map(|shift| (word >> shift) as u16)
        })
        .collect();
    assert_eq!(entries.len(), 512);
    (0..)
        .zip(entries)
        .filter(|&(_, entry)| entry != 0)
        .map(|(page, _)| page << 20)
        .collect()
}

/// The r3 and the r4 of the answer.
pub(super) fn answered(hv: &mut Hypervisor, number: u64, given: [u64; 5]) -> [u64; 2] {
    let disposition = hv.dispatch(&request(number, given));
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {number} {disposition:?}");
    };
    [answer.r3, answer.outputs().expect("a table answer")[0]]
}

#[test]
fn each_page_that_the_console_mapped_for_the_kernel_maps() {
    let offsets = captured_offsets();
    assert_eq!(offsets.len(), 38);
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    answered(&mut hv, GPU_OPEN, [0; 5]);
    let [_, memory] = answered(&mut hv, GPU_MEMORY_ALLOCATE, [0x10_0000, 0, 0, 0, 0]);
    let live = [memory, captured_mode(0), 0, 0, 0];
    let [_, context] = answered(&mut hv, GPU_CONTEXT_ALLOCATE, live);
    let [r3, lpar_address] = answered(&mut hv, ALLOCATE_MEMORY, [0x400_0000, 20, 0, 0, 0]);
    assert_eq!(r3, 0);
    let unmapped = hv.sync_term();
    for &offset in &offsets {
        let given = [context, offset, lpar_address + offset, 0x10_0000, 0];
        assert_eq!(answered(&mut hv, GPU_CONTEXT_IOMAP, given), [0, 0]);
    }
    let pages = hv.groups().gpu().io_page_table();
    let kept: Vec<_> = pages.keys().map(|page| page.page << 20).collect();
    assert_eq!(kept, offsets);
    assert_ne!(hv.sync_term(), unmapped);
}

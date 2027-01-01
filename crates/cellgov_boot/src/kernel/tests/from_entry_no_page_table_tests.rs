use cellgov_effects::FaultKind;
use cellgov_ppu::exec::PpuFault;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, SLB_VALID};

use super::super::from_entry::real_mode_partition;
use super::page_table::{li, lis, ori, oris, DATA_PAGE, ESID_EA, VSID};
use super::*;

/// A supervisor program in real mode that maps the segment at EA
/// 0xC000_0000, turns data translation on and loads from the segment,
/// with no address space selected.
fn program() -> Vec<u32> {
    let slb_valid_high = (SLB_VALID >> 16) as u32;
    vec![
        li(12, 0),
        oris(12, 12, ESID_EA | slb_valid_high),
        lis(13, VSID >> 4),
        ori(13, 13, (VSID & 0xF) << 12),
        // slbmte r13, r12
        0x7C00_0324 | (13 << 21) | (12 << 11),
        li(20, DATA_PAGE),
        oris(20, 20, ESID_EA),
        // mfmsr r8
        0x7C00_00A6 | (8 << 21),
        ori(9, 8, MSR_DR as u32),
        // mtmsrd r9
        0x7C00_0164 | (9 << 21),
        // isync
        0x4C00_012C,
        // ld r10, 0(r20)
        0xE800_0000 | (10 << 21) | (20 << 16),
        B_SELF,
    ]
}

#[test]
fn a_translated_load_before_any_address_space_is_selected_stops_the_run_unmodelled() {
    let code = program();
    let load = ENTRY + 4 * (code.len() as u64 - 2);
    let run = run_kernel_from_entry(&kernel_elf(&code), "4.93", 10_000).unwrap();
    let state =
        "a page table search while the partition holds no page table that the hypervisor loaded";
    assert_eq!(
        run.stop,
        KernelRunStop::Fault {
            thread: 0,
            fault: FaultKind::Guest(PpuFault::Unmodelled(state).guest_code()),
            unmodelled_state: Some(state),
            pc: Some(load),
        }
    );
}

#[test]
fn the_real_mode_partition_holds_no_page_table_and_the_real_mode_offset_it_is_given() {
    let size = 1 << 28;
    let partition = real_mode_partition("4.93", size, size).expect("an offset of one size");
    assert_eq!(partition.sdr1(), None);
    assert_eq!((partition.rm_limit(), partition.rm_offset()), (size, size));
}

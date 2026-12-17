//! Translation while the partition holds no page table that the
//! hypervisor loaded, which CellGov refuses by name.

use std::cell::Cell;

use cellgov_ps3_abi::hw::ppu_mmu::{PTEG_BYTES, PTE_V};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_IR, MSR_SF, SLB_VALID};

use super::translate::NO_LOADED_PAGE_TABLE;
use super::*;
use crate::exec::{PpuFault, PpuInterrupt};
use crate::supervisor::{SlbEntry, SupervisorState};

/// A 64-bit thread with the extra MSR bits `msr`, real mode over 256 MB,
/// SLB entry 0 mapping segment 0 to VSID 0x123, and no page table.
fn thread(msr: u64) -> SupervisorState {
    let mut s = SupervisorState::new(MSR_SF | msr);
    s.partition =
        Partition::without_page_table(1 << 28, 0, Partition::INITIAL.lb()).expect("partition");
    s.slb[0] = SlbEntry {
        esid_v: SLB_VALID,
        vsid_flags: 0x123 << 12,
    };
    s
}

#[test]
fn a_translated_access_with_no_loaded_page_table_stops_unmodelled_and_reads_no_group() {
    // Every group holds an entry for page 1 of VSID 0x123 with PP 10. So a
    // search of a table at real address 0 would translate each access.
    let mut group = [0u8; PTEG_BYTES];
    group[..8].copy_from_slice(&((0x123u64 << 12) | PTE_V).to_be_bytes());
    group[8..16].copy_from_slice(&(0x0234_5000u64 | 0b10).to_be_bytes());
    let reads = Cell::new(0u32);
    let pteg = |_: u64| -> Option<[u8; PTEG_BYTES]> {
        reads.set(reads.get() + 1);
        Some(group)
    };
    let s = thread(MSR_IR | MSR_DR);
    let ea = 0x1234;
    for access in [Access::Load, Access::Store, Access::Fetch] {
        assert_eq!(
            translate_entry(ea, access, &s, whole_groups(pteg)),
            (Err(PpuFault::Unmodelled(NO_LOADED_PAGE_TABLE)), None),
            "{access:?}"
        );
    }
    assert_eq!(no_access_page(ea, &s, whole_groups(pteg)), None);
    assert_eq!(reads.get(), 0, "a thread with no page table searched one");
}

/// [PPC-Book3 p:68 s:5.5.4] A data access with data address translation enabled and an EA with no virtual address takes the Data Segment interrupt.
/// [PPC-Book3 p:29 s:4.2.6] A fetch with instruction address translation disabled is in real addressing mode, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls it.
/// [PPC-Book3 p:30 s:4.2.6.2] Below the RMLR limit, offset real mode ORs EA bits 2:63 with the RMOR offset, which is 0 here.
#[test]
fn with_no_loaded_page_table_an_slb_miss_and_real_mode_still_translate_as_the_architecture_says() {
    let s = thread(MSR_DR);
    let ea = 0x1000_1234;
    assert_eq!(
        translate_entry(ea, Access::Load, &s, |_, _| None).0,
        Err(PpuInterrupt::DataSegment { ea, store: false }.into())
    );
    let fetch = translate_entry(0x1234, Access::Fetch, &s, |_, _| None)
        .0
        .expect("a real mode fetch below the limit");
    assert_eq!(fetch.real(0x1234), Some(0x1234));
}

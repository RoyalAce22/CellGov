//! `write_htab_entry` for a page in a region of a destroyed logical SPE.

use super::*;
use crate::{shadow_storage, AddressSpaceChange, LogicalSpe, SpeChange, SHADOW_STORAGE_BASE};
use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_L, PTE_N, PTE_PP};
use cellgov_ps3_abi::lv1::call::WRITE_HTAB_ENTRY;
use cellgov_ps3_abi::lv1::page_table::PTE_M;
use cellgov_ps3_abi::lv1::spe::WRITE_HTAB_DEAD_SPE_REGION_R3;
use cellgov_time::GuestTicks;

/// The vas id that the console capture `tests/micro/lv2/lv2_vas_boot_record`
/// reads from the 4.93 kernel's record.
const VAS_ID: u64 = 2;

/// The shadow page of the 4.93 kernel's boot SPE, from the capture
/// `lv2_logical_spe_object`.
const SHADOW: u64 = 0x0000_3000_0000_6000;

/// The area of the 4.93 kernel's boot SPE: the 512 KB region of counter
/// value 5.
const AREA: u64 = 0x0000_4c00_0028_0000;

/// The entry index and doubleword 0 of the 4.93 kernel's call for its
/// boot SPE's shadow page [OFW-4.93 lv2_kernel a:0x800000000005e4f0].
const KERNEL_INDEX: u64 = 0x790;
const KERNEL_D0: u64 = 0xD001;

fn request(d0: u64, d1: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: WRITE_HTAB_ENTRY,
        inputs: [0, KERNEL_INDEX, d0, d1, 0, 0, 0, 0],
        pc: 0x8000_0000_0005_e4f0,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(63_164),
        time_base: 0,
    }
}

/// The 4.93 kernel's address space, selected: a 256 KB page table with
/// page shifts 16 and 20.
fn spaces() -> AddressSpaceState {
    let mut spaces = AddressSpaceState::default();
    spaces.apply(AddressSpaceChange::Constructed(AddressSpace {
        vas_id: VAS_ID,
        htab_size_exp: 18,
        page_size_count: 2,
        page_shifts: 0x1014_0000_0000_0000,
        mapping: None,
    }));
    spaces.apply(AddressSpaceChange::Selected(VAS_ID));
    spaces
}

fn destroyed_boot_spe() -> SpeState {
    let mut spes = SpeState::default();
    let spe = LogicalSpe {
        id: 11,
        spe_type: 1,
        vas_id: VAS_ID,
        area: AREA,
        shadow: SHADOW,
        shadow_real: SHADOW_STORAGE_BASE,
    };
    spes.apply(SpeChange::Constructed(spe));
    spes.apply(SpeChange::Destructed(11));
    spes
}

/// The answer to a write of `d0` and `d1` at [`KERNEL_INDEX`], with
/// `other` as doubleword 0 of another entry of the same group.
fn write(d0: u64, d1: u64, other: u64) -> HypercallDisposition {
    let mut storage =
        GuestMemory::from_regions(vec![page_table_storage(), shadow_storage()]).expect("storage");
    let at = entry_address(PAGE_TABLE_STORAGE_BASE, KERNEL_INDEX + 2);
    let range = ByteRange::new(GuestAddr::new(at), 8).expect("range");
    storage
        .apply_commit(range, &other.to_be_bytes())
        .expect("commit");
    write_entry(
        &request(d0, d1),
        Some("4.93"),
        &spaces(),
        &destroyed_boot_spe(),
        &MemoryState::default(),
        &DeviceBusState::default(),
        &storage,
    )
}

#[test]
fn entries_for_a_destroyed_spes_shadow_page_or_area_get_the_dead_region_r3() {
    // An entry equal to the other entry of its group is a duplicate, and
    // lv1's region lookup answers before the duplicate search
    // [OFW-4.93 lv1 a:0x2D3704-0x2D3720].
    let cases = [
        (KERNEL_D0, SHADOW | PTE_M | PTE_N | PTE_PP, 0),
        (KERNEL_D0, SHADOW | PTE_M | PTE_N | PTE_PP, KERNEL_D0),
        (KERNEL_D0, SHADOW | PTE_M | PTE_N | 0b10, 0),
        (KERNEL_D0, AREA | PTE_M | PTE_PP, 0),
        (KERNEL_D0, AREA | PTE_M | PTE_PP, KERNEL_D0),
        (KERNEL_D0 | PTE_L, AREA | PTE_M | 0b10, 0),
    ];
    assert_eq!(cases.len(), 6);
    assert_eq!(WRITE_HTAB_DEAD_SPE_REGION_R3, 0x0000_0000_FFFF_FFFB);
    for (d0, d1, other) in cases {
        assert_eq!(
            write(d0, d1, other),
            lv1_answer(WRITE_HTAB_DEAD_SPE_REGION_R3),
            "d0 {d0:#x} d1 {d1:#x} other {other:#x}"
        );
    }
}

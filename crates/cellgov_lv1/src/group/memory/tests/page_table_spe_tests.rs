//! `write_htab_entry` for a page in a region of a logical SPE.

use super::*;
use crate::{
    shadow_storage, AddressSpaceChange, EnabledSpe, LogicalSpe, SpeChange, SHADOW_STORAGE_BASE,
};
use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_G, PTE_I, PTE_L, PTE_N, PTE_PP};
use cellgov_ps3_abi::lv1::call::WRITE_HTAB_ENTRY;
use cellgov_ps3_abi::lv1::page_table::PTE_M;
use cellgov_ps3_abi::lv1::spe::area::{
    WRITE_HTAB_IDLE_SPE_AREA_R3, WRITE_HTAB_SPE_AREA_PAGE_SIZE_R3,
};
use cellgov_ps3_abi::lv1::spe::{WRITE_HTAB_SHADOW_PAGE_SIZE_R3, WRITE_HTAB_SHADOW_WRITABLE_R3};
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

/// A shadow page whose address is a multiple of 64 KB: the 4 KB region
/// of counter value 16.
const ALIGNED_SHADOW: u64 = 0x0000_3000_0001_0000;

/// The entry index, doubleword 0 and doubleword 1 that CellGov's boot of
/// the 4.93 kernel passes in its call
/// [OFW-4.93 lv2_kernel a:0x800000000005e4f0]. Doubleword 1 holds the
/// shadow page, PP = 0b11, N and M
/// [OFW-4.93 lv2_kernel a:0x800000000005e4d0-0x800000000005e4e8].
const KERNEL_INDEX: u64 = 0x790;
const KERNEL_D0: u64 = 0xD001;
const KERNEL_D1: u64 = SHADOW | PTE_M | PTE_N | PTE_PP;

fn request(index: u64, d0: u64, d1: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: WRITE_HTAB_ENTRY,
        inputs: [0, index, d0, d1, 0, 0, 0, 0],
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

/// The area of an enabled type 0 SPE: the 512 KB region of counter value
/// 32, a multiple of 1 MB.
const ENABLED_AREA: u64 = 0x0000_4c00_0100_0000;

/// These SPEs:
/// - the boot SPE;
/// - an SPE whose shadow page is a multiple of 64 KB;
/// - an SPE that holds the physical SPU 1, which is SPE 7 of the console's
///   chip.
fn spes() -> SpeState {
    let mut spes = SpeState::default();
    let boot = LogicalSpe {
        id: 11,
        spe_type: 1,
        vas_id: VAS_ID,
        area: AREA,
        shadow: SHADOW,
        shadow_real: SHADOW_STORAGE_BASE,
    };
    let aligned = LogicalSpe {
        id: 12,
        area: 0x0000_4c00_0078_0000,
        shadow: ALIGNED_SHADOW,
        shadow_real: SHADOW_STORAGE_BASE + 0x1000,
        ..boot
    };
    let enabled = LogicalSpe {
        id: 36,
        spe_type: 0,
        area: ENABLED_AREA,
        shadow: 0x0000_3000_0002_1000,
        shadow_real: SHADOW_STORAGE_BASE + 0x2000,
        ..boot
    };
    for spe in [boot, aligned, enabled] {
        spes.apply(SpeChange::Constructed(spe));
    }
    spes.apply(SpeChange::Enabled(EnabledSpe { spe: 36, spu: 1 }));
    spes
}

fn storage() -> GuestMemory {
    GuestMemory::from_regions(vec![page_table_storage(), shadow_storage()]).expect("storage")
}

fn write(index: u64, d0: u64, d1: u64, storage: &GuestMemory) -> HypercallDisposition {
    write_entry(
        &request(index, d0, d1),
        Some("4.93"),
        &spaces(),
        &spes(),
        &MemoryState::default(),
        &DeviceBusState::default(),
        storage,
    )
}

fn refusal_what(d: &HypercallDisposition) -> Option<&'static str> {
    match d {
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) => {
            Some(what.thing)
        }
        _ => None,
    }
}

fn written(stored: u64) -> HypercallDisposition {
    let mut bytes = KERNEL_D0.to_be_bytes().to_vec();
    bytes.extend_from_slice(&stored.to_be_bytes());
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    answer.effects.push(Effect::SharedWriteIntent {
        range: ByteRange::new(
            GuestAddr::new(entry_address(PAGE_TABLE_STORAGE_BASE, KERNEL_INDEX)),
            16,
        )
        .expect("range"),
        bytes: WritePayload::new(bytes),
        source: UnitId::new(1),
        source_time: GuestTicks::new(63_164),
    });
    HypercallDisposition::Answered(answer)
}

#[test]
fn the_kernels_boot_entry_maps_the_shadow_page_at_its_storage_page() {
    assert_eq!(
        write(KERNEL_INDEX, KERNEL_D0, KERNEL_D1, &storage()),
        written(SHADOW_STORAGE_BASE | PTE_M | PTE_N | PTE_PP)
    );
}

#[test]
fn shadow_page_entries_that_lv1s_translation_refuses_get_its_r3() {
    // lv1's translation checks the page's size before the read only flag
    // [OFW-4.93 lv1 a:0x2FF7C0-0x2FF7E0], and lv1's writer sets that flag
    // for PP = 0b11 alone [OFW-4.93 lv1 a:0x2D308C-0x2D30B0].
    let cases = [
        (
            KERNEL_D0,
            KERNEL_D1 & !PTE_PP | 0b10,
            WRITE_HTAB_SHADOW_WRITABLE_R3,
        ),
        (
            KERNEL_D0,
            KERNEL_D1 & !PTE_PP | 0b01,
            WRITE_HTAB_SHADOW_WRITABLE_R3,
        ),
        (
            KERNEL_D0 | PTE_L,
            ALIGNED_SHADOW | PTE_M | PTE_PP,
            WRITE_HTAB_SHADOW_PAGE_SIZE_R3,
        ),
        (
            KERNEL_D0 | PTE_L,
            ALIGNED_SHADOW | PTE_M | 0b10,
            WRITE_HTAB_SHADOW_PAGE_SIZE_R3,
        ),
        (KERNEL_D0, AREA | PTE_I | 0b10, WRITE_HTAB_IDLE_SPE_AREA_R3),
        (
            KERNEL_D0 | PTE_L,
            ENABLED_AREA | large_page_bits(1) | PTE_I | 0b10,
            WRITE_HTAB_SPE_AREA_PAGE_SIZE_R3,
        ),
    ];
    assert_eq!(cases.len(), 6);
    for (d0, d1, r3) in cases {
        assert_eq!(
            write(KERNEL_INDEX, d0, d1, &storage()),
            lv1_answer(r3),
            "d0 {d0:#x} d1 {d1:#x}"
        );
    }
}

#[test]
fn a_writable_shadow_page_entry_that_duplicates_another_answers_duplicate_entry() {
    // lv1's writer searches for a duplicate before it translates the page
    // [OFW-4.93 lv1 a:0x2D2F20-0x2D3038].
    let mut storage = storage();
    let other = (KERNEL_INDEX & !7) + 2;
    let range = ByteRange::new(
        GuestAddr::new(entry_address(PAGE_TABLE_STORAGE_BASE, other)),
        8,
    )
    .expect("range");
    storage
        .apply_commit(range, &KERNEL_D0.to_be_bytes())
        .expect("commit");
    assert_eq!(
        write(KERNEL_INDEX, KERNEL_D0, KERNEL_D1 & !PTE_PP, &storage),
        lv1_answer(WRITE_HTAB_DUPLICATE_R3)
    );
}

#[test]
fn a_large_page_that_covers_a_shadow_page_from_below_is_refused() {
    // lv1 selects the region by the page's start address
    // [OFW-4.93 lv1 a:0x2D2510] [OFW-4.93 lv1 a:0x2D2614-0x2D262C]. So this 64 KB page is
    // not a shadow page, and CellGov holds no region for it.
    let below = SHADOW & !0xFFFF;
    let d1 = below | PTE_M | PTE_PP;
    let d = write(KERNEL_INDEX, KERNEL_D0 | PTE_L, d1, &storage());
    assert_eq!(
        refusal_what(&d),
        Some("a valid entry whose page lies outside the partition's real mode region")
    );
}

#[test]
fn the_kernels_area_entries_store_the_chip_spes_real_address_and_an_io_wimg() {
    // The kernel keeps the bits 0x1BF of its flags 0x2021020 for the local
    // store and 0x2021028 for the two register areas
    // [OFW-4.93 lv2_kernel a:0x80000000000358c4-0x800000000003595c]
    // [OFW-4.93 lv2_kernel a:0x800000000005e4d0-0x800000000005e4e8].
    // The physical SPU 1 is SPE 7 of the chip, whose area starts at
    // 7 * 0x80000 [CBE-Handbook p:122 s:5.1]. lv1 keeps the caller's G only
    // for a local store page [OFW-4.93 lv1 a:0x2D31A8-0x2D31D4].
    let cases = [
        (0, PTE_I, 0x200_0038_0000 | PTE_I),
        (0x3_F000, PTE_I | PTE_G, 0x200_003B_F000 | PTE_I | PTE_G),
        (0x4_0000, PTE_I | PTE_G, 0x200_003C_0000 | PTE_I | PTE_G),
        (0x4_0000, PTE_I, 0x200_003C_0000 | PTE_I | PTE_G),
        (0x6_4000, PTE_I | PTE_G, 0x200_003E_4000 | PTE_I | PTE_G),
    ];
    assert_eq!(cases.len(), 5);
    for (offset, wimg, stored) in cases {
        let d1 = (ENABLED_AREA + offset) | wimg;
        assert_eq!(
            write(KERNEL_INDEX, KERNEL_D0, d1, &storage()),
            written(stored),
            "offset {offset:#x} wimg {wimg:#x}"
        );
    }
}

#[test]
fn a_shadow_page_with_no_storage_is_refused() {
    let table_only = GuestMemory::from_regions(vec![page_table_storage()]).expect("storage");
    assert_eq!(
        refusal_what(&write(KERNEL_INDEX, KERNEL_D0, KERNEL_D1, &table_only)),
        Some("a valid entry whose page CellGov holds no storage for")
    );
}

#[test]
fn a_page_that_ends_at_the_real_mode_size_is_written_and_the_next_is_refused() {
    let rm_size = memory::real_mode_size("4.93").expect("4.93 real mode size");
    assert!(rm_size + 0x1000 <= PAGE_TABLE_STORAGE_BASE);
    let last = rm_size - 0x1000;
    let storage = GuestMemory::from_regions(vec![
        Region::new(last, 0x2000, "real mode end", PageSize::Page4K),
        page_table_storage(),
        shadow_storage(),
    ])
    .expect("storage");
    assert_eq!(
        write(KERNEL_INDEX, KERNEL_D0, last | 0b10, &storage),
        written(last | PTE_M | 0b10)
    );
    assert_eq!(
        refusal_what(&write(KERNEL_INDEX, KERNEL_D0, rm_size | 0b10, &storage)),
        Some("a valid entry whose page lies outside the partition's real mode region")
    );
}

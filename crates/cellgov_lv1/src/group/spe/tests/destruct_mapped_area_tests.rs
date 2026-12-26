//! `destruct_logical_spe` while a page table entry maps a page of the
//! SPE's area or its shadow page.

use super::tests::{held, request};
use super::*;
use crate::group::memory::page_table::{page_table_storage, PAGE_TABLE_STORAGE_BASE};
use crate::group::spe::{id_checks, shadow_storage, EnabledSpe};
use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_BYTES, PTE_I, PTE_V};
use cellgov_ps3_abi::lv1::page_table::page_table_entries;

/// The area of the physical SPU 2, which is SPE 5 of the console's chip,
/// at 5 * 0x80000 [CBE-Handbook p:122 s:5.1].
const AREA: u64 = 0x200_0028_0000;

/// The page table storage with `doubleword0` and `doubleword1` in entry
/// `index` of the first table, and the shadow pages.
fn storage(index: u64, doubleword0: u64, doubleword1: u64) -> GuestMemory {
    let mut storage =
        GuestMemory::from_regions(vec![page_table_storage(), shadow_storage()]).expect("storage");
    let mut bytes = doubleword0.to_be_bytes().to_vec();
    bytes.extend_from_slice(&doubleword1.to_be_bytes());
    let at = GuestAddr::new(PAGE_TABLE_STORAGE_BASE + index * PTE_BYTES as u64);
    let range = ByteRange::new(at, PTE_BYTES as u64).expect("range");
    storage.apply_commit(range, &bytes).expect("commit");
    storage
}

#[test]
fn a_destruct_clears_v_in_an_entry_that_maps_the_shadow_page_or_the_enabled_spes_area() {
    // The teardown unmaps the pages of both regions
    // [OFW-4.93 lv1 a:0x2FF23C] [OFW-4.93 lv1 a:0x2FF390], and each unmap
    // clears V [OFW-4.93 lv1 a:0x2D3C6C-0x2D3C7C].
    let id = id_checks::type_0_calls()[2].id;
    let mut hv = held();
    id_checks::hold_type_0_spes(&mut hv);
    let space = hv.address_spaces().spaces().first().expect("the space");
    let last = page_table_entries(space.htab_size_exp) - 1;
    assert_eq!(
        hv.address_spaces().table_real(space.vas_id),
        Some(PAGE_TABLE_STORAGE_BASE)
    );
    let spe = hv.groups().spe().spes().spe(id).expect("the SPE");
    let shadow = spe.shadow_real;
    // Each row: whether the SPE holds the SPU 2; the entry's index,
    // doubleword 0 and real address; and whether the call clears its V.
    let cases = [
        (true, 0, PTE_V, AREA, true),
        (true, last, PTE_V, AREA + 0x7_F000, true),
        (true, 0, 0, AREA, false),
        (true, 0, PTE_V, AREA - 0x1000, false),
        (true, last, PTE_V, AREA + 0x8_0000, false),
        (false, 0, PTE_V, AREA, false),
        (true, 5, PTE_V, shadow, true),
        (false, 5, PTE_V, shadow, true),
        (false, 5, PTE_V, shadow - 0x1000, false),
        (false, 5, PTE_V, shadow + 0x1000, false),
    ];
    assert_eq!(cases.len(), 10);
    for (enabled, index, doubleword0, real, clears) in cases {
        let mut hv = hv.clone();
        let r = request(id);
        let mut expected = Vec::new();
        if enabled {
            hv.apply_change_unchecked(SpeChange::Enabled(EnabledSpe { spe: id, spu: 2 }).into());
            expected.push(id_checks::status_write(&r, id, 0));
        }
        if clears {
            let at = PAGE_TABLE_STORAGE_BASE + index * PTE_BYTES as u64;
            expected.push(Effect::SharedWriteIntent {
                range: ByteRange::new(GuestAddr::new(at), 8).expect("range"),
                bytes: WritePayload::new(vec![0; 8]),
                source: r.unit,
                source_time: r.tick,
            });
        }
        let d = hv.dispatch_with(&r, &storage(index, doubleword0, real | PTE_I));
        let row = format!("enabled {enabled} index {index:#x} real {real:#x} {doubleword0:#x}");
        let HypercallDisposition::Answered(answer) = &d else {
            panic!("{row}: {d:?}");
        };
        assert_eq!(answer.r3, 0, "{row}");
        assert_eq!(answer.effects, expected, "{row}");
        assert!(hv.groups().spe().spes().spe(id).is_none(), "{row}");
    }
}

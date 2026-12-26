use super::*;
use crate::group::memory::address_space::AddressSpace;
use crate::group::memory::page_table::{page_table_storage, PAGE_TABLE_STORAGE_BASE};
use crate::AddressSpaceChange;
use cellgov_event::UnitId;
use cellgov_mem::{DmaView, OwnedBytes, PageSize, Region, RegisterStore, RegisterWord};
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_H, PTE_L};
use cellgov_ps3_abi::lv1::call::DESTRUCT_LOGICAL_SPE;
use cellgov_ps3_abi::lv1::page_table::page_table_entries;
use cellgov_time::GuestTicks;

/// The real address of the device's one register word.
const FILE: u64 = 0x240_0381_0010;
const REGION: Range<u64> = 0x1100_1000..0x1100_2000;
const AREA: Range<u64> = 0x200_0028_0000..0x200_0030_0000;

fn request() -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: DESTRUCT_LOGICAL_SPE,
        inputs: [0; 8],
        pc: 0x8000_0000_0003_5d98,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(9),
        time_base: 0,
    }
}

/// Two address spaces with a 256 KB page table each.
fn spaces() -> AddressSpaceState {
    let mut spaces = AddressSpaceState::default();
    for vas_id in [2, 30] {
        spaces.apply(AddressSpaceChange::Constructed(AddressSpace {
            vas_id,
            htab_size_exp: 18,
            page_size_count: 2,
            page_shifts: 0x1014_0000_0000_0000,
            mapping: None,
        }));
    }
    spaces
}

fn write_of(address: u64, doubleword0: u64) -> Effect {
    Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(address), 8).expect("range"),
        bytes: WritePayload::new(doubleword0.to_be_bytes().to_vec()),
        source: request().unit,
        source_time: request().tick,
    }
}

#[test]
fn the_valid_entries_of_each_table_that_map_the_regions_lose_only_v() {
    // lv1 stores doubleword 0 with only V cleared, and stores no
    // doubleword 1 [OFW-4.93 lv1 a:0x2D3C6C-0x2D3C7C].
    let spaces = spaces();
    let tables = [2, 30].map(|vas_id| spaces.table_real(vas_id).expect("a table"));
    assert_ne!(tables[0], tables[1]);
    let last = page_table_entries(18) - 1;
    let software = 0x0012_3456_7890_1258 | PTE_H;
    // Each row: the table, the entry, its doublewords, and whether the
    // unmap clears V. Bits 0 and 1 of doubleword 1 lie outside the RPN
    // field [PPC-Book3 p:36 s:4.5.1].
    let rows = [
        (0, 0, software | PTE_V, REGION.start | 0x1B7, true),
        (0, 1, software, REGION.start, false),
        (0, 2, PTE_V, REGION.start - 0x1000, false),
        (0, 3, PTE_V, REGION.end, false),
        (0, 4, PTE_V, REGION.start | (3 << 62), true),
        (0, last, PTE_V, AREA.end - 0x1000, true),
        (1, 0, PTE_V | PTE_L, AREA.start | 0x1_0000, true),
        (1, 9, PTE_V, AREA.start - 0x1000, false),
        (1, last, PTE_V, AREA.end, false),
    ];
    let second_table = Region::new(
        tables[1],
        htab_size(18) as usize,
        "second page table",
        PageSize::Page64K,
    );
    // Each layout: the storage, the first table that it holds, and the count
    // of entries that the unmap clears.
    let layouts = [(page_table_storage(), 0, 4), (second_table, 1, 1)];
    for (region, first_table, count) in layouts {
        let mut storage = GuestMemory::from_regions(vec![region]).expect("storage");
        let mut expected = Vec::new();
        for (table, index, doubleword0, doubleword1, cleared) in rows {
            if table < first_table {
                continue;
            }
            let address = tables[table] + index * 16;
            let mut bytes = u64::to_be_bytes(doubleword0).to_vec();
            bytes.extend_from_slice(&u64::to_be_bytes(doubleword1));
            let range = ByteRange::new(GuestAddr::new(address), 16).expect("range");
            storage.apply_commit(range, &bytes).expect("commit");
            if cleared {
                expected.push(write_of(address, doubleword0 & !1));
            }
        }
        assert_eq!(expected.len(), count, "first table {first_table}");
        assert_eq!(
            unmap_reals(&request(), &storage, &spaces, &[REGION, AREA]),
            Ok(expected),
            "first table {first_table}"
        );
    }
}

fn refuse_stores(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 8)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

#[test]
fn a_search_of_the_tables_stops_at_an_owned_byte() {
    let addr = PAGE_TABLE_STORAGE_BASE + 6 * 16 + 8;
    let mut storage = GuestMemory::from_regions(vec![page_table_storage()]).expect("storage");
    storage
        .declare_unmodelled(FILE - 0x10, 0x1000)
        .expect("span");
    let word = RegisterWord::known(u32::try_from(addr).expect("a word"));
    storage
        .declare_registers(&[(FILE, word)], refuse_stores)
        .expect("registers");
    storage
        .declare_register_owner(FILE, at_word)
        .expect("owner");
    assert_eq!(
        unmap_reals(&request(), &storage, &spaces(), &[REGION]),
        Err(TableUnread::Owned {
            addr,
            owner: FILE,
            owners: 1,
        })
    );
}

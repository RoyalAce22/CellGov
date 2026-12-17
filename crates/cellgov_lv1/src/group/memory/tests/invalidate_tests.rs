use super::*;
use crate::answer::HypercallRefusal;
use crate::group::memory::page_table::{page_table_storage, PAGE_TABLE_STORAGE_BASE};
use crate::state::Hypervisor;
use crate::AddressSpaceChange;
use cellgov_event::UnitId;
use cellgov_mem::{PageSize, Region};
use cellgov_ps3_abi::hw::ppu_mmu::{PPE_PTE_LP, PTE_L, PTE_PP, PTE_V};
use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::call::{
    CONSTRUCT_VIRTUAL_ADDRESS_SPACE, READ_HTAB_ENTRIES, SELECT_VIRTUAL_ADDRESS_SPACE,
    WRITE_HTAB_ENTRY,
};
use cellgov_ps3_abi::lv1::page_table::{HTAB_NO_ENTRY_R3, LARGE_PAGE_FIELD, PTE_M};
use cellgov_time::GuestTicks;

/// The vas id that the console capture `tests/micro/lv2/lv2_vas_boot_record`
/// reads from the 4.93 kernel's record.
fn vas_id() -> u64 {
    game_os_boot_vas_id("4.93").expect("the 4.93 boot vas id")
}

/// The 4.93 kernel's page shifts, 16 and 20.
const SHIFTS: u64 = 0x1014_0000_0000_0000;

/// A 4 KB page's address: VSID 0x123.
const ADDRESS: u64 = 0x0000_0012_3456_7000;

fn call(number: u64, inputs: [u64; 5]) -> HypercallRequest {
    let [r3, r4, r5, r6, r7] = inputs;
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs: [r3, r4, r5, r6, r7, 0, 0, 0],
        pc: 0x8000_0000_0005_d2a0,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(9),
        time_base: 0,
    }
}

fn invalidate_request(high: u64, address: u64, size: u64, shift: u64) -> HypercallRequest {
    call(INVALIDATE_HTAB_ENTRIES, [0, high, address, size, shift])
}

/// The 4.93 kernel's address space, selected unless `selected` is unset:
/// a 256 KB page table at the storage base.
fn spaces(selected: bool) -> AddressSpaceState {
    let mut spaces = AddressSpaceState::default();
    spaces.apply(AddressSpaceChange::Constructed(AddressSpace {
        vas_id: vas_id(),
        htab_size_exp: 18,
        page_size_count: 2,
        page_shifts: SHIFTS,
        mapping: None,
    }));
    if selected {
        spaces.apply(AddressSpaceChange::Selected(vas_id()));
    }
    spaces
}

/// The page table storage and the first 2 MB of real mode memory.
fn storage() -> GuestMemory {
    GuestMemory::from_regions(vec![
        Region::new(0, 0x20_0000, "real mode", PageSize::Page64K),
        page_table_storage(),
    ])
    .expect("storage")
}

/// Writes the doublewords `entry` at entry `index` of the table at the
/// storage base.
fn put(storage: &mut GuestMemory, index: u64, entry: [u64; 2]) {
    let range = ByteRange::new(
        GuestAddr::new(entry_address(PAGE_TABLE_STORAGE_BASE, index)),
        16,
    )
    .expect("range");
    let [d0, d1] = entry.map(u64::to_be_bytes);
    storage
        .apply_commit(range, &[d0, d1].concat())
        .expect("commit");
}

fn apply(storage: &mut GuestMemory, disposition: &HypercallDisposition) {
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("answered: {disposition:?}");
    };
    for effect in &answer.effects {
        let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
            panic!("a write: {effect:?}");
        };
        storage.apply_commit(*range, bytes.bytes()).expect("commit");
    }
}

fn invalidate(storage: &GuestMemory, request: &HypercallRequest) -> HypercallDisposition {
    invalidate_entries(request, Some("4.93"), &spaces(true), storage)
}

/// The answer that clears doubleword 0 of each entry of `indices`.
fn cleared(indices: &[u64]) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, []);
    for &index in indices {
        answer.effects.push(Effect::SharedWriteIntent {
            range: ByteRange::new(
                GuestAddr::new(entry_address(PAGE_TABLE_STORAGE_BASE, index)),
                8,
            )
            .expect("range"),
            bytes: WritePayload::new(vec![0; 8]),
            source: UnitId::new(1),
            source_time: GuestTicks::new(9),
        });
    }
    HypercallDisposition::Answered(answer)
}

fn refusal_what(d: &HypercallDisposition) -> Option<&'static str> {
    match d {
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) => Some(what),
        _ => None,
    }
}

#[test]
fn an_entry_that_write_htab_entry_wrote_reads_invalid_after_its_invalidation() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let mut storage = storage();
    hv.dispatch_with(
        &call(CONSTRUCT_VIRTUAL_ADDRESS_SPACE, [0, 2, SHIFTS, 0, 0]),
        &storage,
    );
    hv.dispatch_with(
        &call(SELECT_VIRTUAL_ADDRESS_SPACE, [vas_id(), 0, 0, 0, 0]),
        &storage,
    );
    assert_eq!(
        hv.address_spaces().table_real(vas_id()),
        Some(PAGE_TABLE_STORAGE_BASE)
    );
    let group = invalidate_primary_group(0, ADDRESS, 12, 18);
    let d0 = invalidate_match(0, ADDRESS, false) | 0x40;
    let write = call(WRITE_HTAB_ENTRY, [0, group + 3, d0, 0x1000 | PTE_PP, 0]);
    let written = hv.dispatch_with(&write, &storage);
    apply(&mut storage, &written);
    let read = call(READ_HTAB_ENTRIES, [0, group, 0, 0, 0]);
    let before = HypercallAnswer::lv1_status(0, [0, 0, 0, d0, 0x1000 | PTE_M | PTE_PP, 0, 0]);
    assert_eq!(
        hv.dispatch_with(&read, &storage),
        HypercallDisposition::Answered(before)
    );
    let answer = hv.dispatch_with(&invalidate_request(0, ADDRESS, 0x1000, 12), &storage);
    assert_eq!(answer, cleared(&[group + 3]));
    apply(&mut storage, &answer);
    let after = HypercallAnswer::lv1_status(0, [0, 0, 0, 0, 0x1000 | PTE_M | PTE_PP, 0, 0]);
    assert_eq!(
        hv.dispatch_with(&read, &storage),
        HypercallDisposition::Answered(after)
    );
}

#[test]
fn a_small_page_search_clears_each_valid_match_of_its_two_groups() {
    let primary = invalidate_primary_group(0, ADDRESS, 12, 18);
    let secondary = other_group(primary, 18);
    let wanted = invalidate_match(0, ADDRESS, false);
    let mut storage = storage();
    let entries = [
        (primary + 1, wanted | 0x78),
        (primary + 2, wanted | PTE_H),
        (primary + 4, wanted | PTE_L),
        (primary + 6, wanted),
        (primary + 7, wanted & !PTE_V),
        (secondary + 5, wanted | PTE_H),
        (secondary + 6, wanted),
        (primary + 8, wanted),
    ];
    for (index, d0) in entries {
        put(&mut storage, index, [d0, 0x1000]);
    }
    let mut expected = [primary + 1, primary + 6, secondary + 5];
    expected.sort_unstable();
    assert_eq!(
        invalidate(&storage, &invalidate_request(0, ADDRESS, 0x1000, 12)),
        cleared(&expected)
    );
}

#[test]
fn a_large_page_search_clears_only_entries_of_its_page_size() {
    let address = ADDRESS & !0xF_FFFF;
    let group = invalidate_primary_group(0, address, 20, 18);
    let wanted = invalidate_match(0, address, true);
    let mut storage = storage();
    let entries = [
        (group, [wanted, address | PPE_PTE_LP]),
        (group + 1, [wanted, address]),
        (group + 2, [wanted, LARGE_PAGE_FIELD]),
        (group + 3, [wanted & !PTE_L, address | PPE_PTE_LP]),
    ];
    for (index, entry) in entries {
        put(&mut storage, index, entry);
    }
    assert_eq!(
        invalidate(&storage, &invalidate_request(0, address, 0x10_0000, 20)),
        cleared(&[group])
    );
}

#[test]
fn a_page_whose_end_wraps_to_0_carries_1_into_the_high_bits() {
    let last = !0xFFF;
    assert_eq!(invalidate_primary_group(0, last, 12, 18), 0);
    assert_eq!(invalidate_primary_group(1, 0, 12, 18), 0);
    let mut storage = storage();
    put(&mut storage, 0, [invalidate_match(0, 0, false), 0]);
    put(&mut storage, 1, [invalidate_match(1, 0, false), 0]);
    put(&mut storage, 2, [invalidate_match(0, last, false), 0]);
    assert_eq!(
        invalidate(&storage, &invalidate_request(0, last, 0x2000, 12)),
        cleared(&[1, 2])
    );
}

#[test]
fn each_failed_check_answers_its_marked_r3_in_lv1_order() {
    let cases = [
        (1 << 49, 0x800, 0x800, 12, INVALIDATE_HTAB_HIGH_R3),
        (0, 0x800, 0x800, 12, INVALIDATE_HTAB_SIZE_R3),
        (0, 0x800, 0, 12, INVALIDATE_HTAB_ADDRESS_R3),
        (0, 0x1000, 0, 16, INVALIDATE_HTAB_ADDRESS_R3),
        (0, 0x800, 0, 24, INVALIDATE_HTAB_ADDRESS_R3),
        (0, 0, 0x1000, 64, INVALIDATE_HTAB_SIZE_R3),
        (0, 0, 0, 64, INVALIDATE_HTAB_SHIFT_R3),
        (0, 0, 0, 24, INVALIDATE_HTAB_SHIFT_R3),
    ];
    assert_eq!(cases.len(), 8);
    for (high, address, size, shift, r3) in cases {
        let request = invalidate_request(high, address, size, shift);
        assert_eq!(
            invalidate(&storage(), &request),
            lv1_answer(r3),
            "high {high:#x} address {address:#x} size {size:#x} shift {shift}"
        );
    }
    let request = invalidate_request((1 << 49) - 1, 0, 0, 12);
    assert_eq!(invalidate(&storage(), &request), cleared(&[]));
    let unselected = invalidate_entries(&request, Some("4.93"), &spaces(false), &storage());
    assert_eq!(unselected, lv1_answer(HTAB_NO_ENTRY_R3));
    let each_check_fails = invalidate_request(1 << 49, 0x800, 0x800, 64);
    let unselected =
        invalidate_entries(&each_check_fails, Some("4.93"), &spaces(false), &storage());
    assert_eq!(unselected, lv1_answer(HTAB_NO_ENTRY_R3));
}

#[test]
fn a_long_range_or_a_table_with_no_storage_refuses_and_a_size_of_0_reads_no_entry() {
    let no_storage = GuestMemory::new(0);
    assert_eq!(
        invalidate(&no_storage, &invalidate_request(0, ADDRESS, 0, 12)),
        cleared(&[]),
        "a size of 0 reads no entry"
    );
    assert_eq!(
        refusal_what(&invalidate(
            &no_storage,
            &invalidate_request(0, ADDRESS, 0x1000, 12)
        )),
        Some("a page table invalidation with no storage for the table")
    );
    let longest = INVALIDATE_PAGE_LIMIT << 12;
    assert_eq!(
        refusal_what(&invalidate(
            &no_storage,
            &invalidate_request(0, 0, longest + 0x1000, 12)
        )),
        Some("a page table invalidation of more pages than CellGov searches in one call")
    );
    assert_eq!(
        refusal_what(&invalidate(
            &no_storage,
            &invalidate_request(0, 0, longest, 12)
        )),
        Some("a page table invalidation with no storage for the table")
    );
}

use super::*;
use crate::answer::{unmodelled, HypercallRefusal};
use crate::group::gpu::device_map::tests as map;
use crate::group::memory::address_space::AddressSpace;
use crate::group::state::GroupStates;
use crate::{page_table_storage, AddressSpaceChange, MemoryChange, PAGE_TABLE_STORAGE_BASE};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, DmaView, GuestAddr, OwnedBytes, RegisterStore, RegisterWord};

/// The `sc` of the 4.93 kernel's unmap function
/// [OFW-4.93 lv2_kernel a:0x80000000000E910C].
const KERNEL_SC: u64 = 0x8000_0000_000E_910C;

/// The counter value before the first map of a test.
const TAKEN: u64 = 0x54;

fn request(device: u64) -> HypercallRequest {
    HypercallRequest {
        number: GPU_DEVICE_UNMAP,
        pc: KERNEL_SC,
        ..map::request(device)
    }
}

/// Runs the call at 4.93 and applies its changes. The result is r3, after
/// a check that r4 to r10 are 0.
fn unmap(groups: &mut GroupStates, device: u64) -> u64 {
    let disposition = unmap_device(&request(device), Some("4.93"), groups.gpu());
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {disposition:?}");
    };
    assert_eq!(answer.outputs(), Some([0; 7]));
    for change in answer.changes {
        groups.apply(change);
    }
    answer.r3
}

/// The real address of the one register word of a test's device.
const FILE: u64 = 0x240_0381_0010;

fn refuse_stores(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 8)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

/// [OFW-4.93 lv1 a:0x20B470-0x20B47C] fails the call when the free fails.
#[test]
fn an_unmap_reads_the_page_tables_only_when_it_succeeds() {
    // Doubleword 1 of entry 6 of the one page table.
    let owned = PAGE_TABLE_STORAGE_BASE + 6 * 16 + 8;
    let mut storage = GuestMemory::from_regions(vec![page_table_storage()]).expect("storage");
    storage
        .declare_unmodelled(FILE - 0x10, 0x1000)
        .expect("span");
    let word = RegisterWord::known(u32::try_from(owned).expect("a word"));
    storage
        .declare_registers(&[(FILE, word)], refuse_stores)
        .expect("registers");
    storage
        .declare_register_owner(FILE, at_word)
        .expect("owner");
    let mut spaces = AddressSpaceState::default();
    spaces.apply(AddressSpaceChange::Constructed(AddressSpace {
        vas_id: 2,
        htab_size_exp: 18,
        page_size_count: 2,
        page_shifts: 0x1014_0000_0000_0000,
        mapping: None,
    }));
    let mut groups = map::opened(TAKEN);
    map::run(&mut groups, 8);
    let unmapped = |device| {
        let call = request(device);
        let answer = unmap_device(&call, Some("4.93"), groups.gpu());
        with_entries_unmapped(answer, &call, &spaces, &storage)
    };
    assert_eq!(
        unmapped(1),
        HypercallDisposition::Answered(HypercallAnswer::lv1_status(0xFFFF_FFFA, [])),
        "device 1 is not mapped"
    );
    assert_eq!(
        unmapped(8),
        HypercallDisposition::Refused(HypercallRefusal::DeviceOwnedByte {
            number: GPU_DEVICE_UNMAP,
            unit: UnitId::new(1),
            pc: KERNEL_SC,
            what: "a gpu_device_unmap call's page table search",
            addr: owned,
            owner: FILE,
            owners: 1,
        })
    );
}

/// - [OFW-4.93 lv1 a:0x21F4FC-0x21F528] frees the region of device 1.
/// - [OFW-4.93 lv1 a:0x20B490-0x20B49C] then clears the slot of device 1.
#[test]
fn an_unmapped_device_leaves_the_other_regions_and_the_counter() {
    let mut groups = map::opened(TAKEN);
    for device in [8, 1, 2] {
        map::run(&mut groups, device);
    }
    assert_eq!(unmap(&mut groups, 1), 0);
    let held: Vec<_> = groups.gpu().device_regions().keys().copied().collect();
    assert_eq!(held, [2, 8]);
    assert_eq!(groups.memory().regions().next_counter(), Some(TAKEN + 4));
    assert_eq!(
        map::run(&mut groups, 1),
        (0, 0x3000_0005_8000, 0x1000),
        "a second map takes the next counter value"
    );
}

/// - [OFW-4.93 lv1 a:0x20B410-0x20B430] frees the region of device 8.
/// - [OFW-4.93 lv1 a:0x2CF860-0x2CF8C0] takes the address out of the set.
#[test]
fn a_wrapped_counter_takes_the_address_of_an_unmapped_device() {
    // The address of a region of 4 KB holds this count of counter values.
    const VALUES: u64 = 1 << 30;
    let mut groups = map::opened(TAKEN);
    let first = map::run(&mut groups, 8);
    assert_eq!(unmap(&mut groups, 8), 0);
    groups.apply(MemoryChange::CounterTaken(VALUES + TAKEN).into());
    assert_eq!(map::run(&mut groups, 8), first);
}

/// - [OFW-4.93 lv1 a:0x20D9DC-0x20D9F8] checks for the GPU open.
/// - [OFW-4.93 lv1 a:0x20B448-0x20B46C] fails a device above 15.
/// - [OFW-4.93 lv1 a:0x20B470-0x20B47C] fails the call when the free fails.
/// - [OFW-4.93 lv1 a:0x21F4CC-0x21F4F8] fails device 1 with no region.
#[test]
fn a_call_that_names_no_mapped_device_fails_and_changes_nothing() {
    const ILLEGAL: u64 = 0xFFFF_FFEF;
    const NO_ENTRY: u64 = 0xFFFF_FFFA;
    let mapped = || {
        let mut groups = map::opened(TAKEN);
        map::run(&mut groups, 8);
        groups
    };
    let cases = [
        (GroupStates::default(), 8, ILLEGAL),
        (mapped(), 16, ILLEGAL),
        (mapped(), 1 << 32 | 8, ILLEGAL),
        (mapped(), 0, NO_ENTRY),
        (mapped(), 1, NO_ENTRY),
        (mapped(), 2, NO_ENTRY),
        (mapped(), 15, NO_ENTRY),
    ];
    for (mut groups, device, r3) in cases {
        let before = groups.clone();
        assert_eq!(unmap(&mut groups, device), r3, "{device:#x}");
        assert_eq!(groups, before, "{device:#x}");
    }
}

#[test]
fn a_call_at_an_unread_firmware_is_refused_by_name() {
    let groups = map::opened(TAKEN);
    for firmware in [None, Some("4.92")] {
        assert_eq!(
            unmap_device(&request(8), firmware, groups.gpu()),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: GPU_DEVICE_UNMAP,
                unit: UnitId::new(1),
                pc: KERNEL_SC,
                what: unmodelled("a gpu_device_unmap at a firmware whose lv1 handler is not read"),
            }),
            "{firmware:?}"
        );
    }
}

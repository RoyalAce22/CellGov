use super::*;
use crate::AddressSpaceChange;
use cellgov_event::UnitId;
use cellgov_mem::{DmaView, OwnedBytes, RegisterStore, RegisterWord};
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_H, PTE_PP};
use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::call::{READ_HTAB_ENTRIES, WRITE_HTAB_ENTRY};
use cellgov_ps3_abi::lv1::page_table::PTE_M;
use cellgov_time::GuestTicks;

/// The real address of the device's one register word, outside every
/// region of [`storage`].
const FILE: u64 = 0x240_0381_0010;
/// The bytes the device owns from the address its word holds.
const OWNED_LEN: u64 = 8;
/// A valid doubleword 0 with software bit 0x40 set, as the 4.93 kernel's
/// insert routine can build it [OFW-4.93 lv2_kernel a:0x800000000005d58c-0x800000000005d5b0].
const D0: u64 = 0x0000_0012_3456_7841;
/// A small page in real mode memory.
const D1: u64 = 0x0000_0000_0012_3000 | PTE_PP;
/// The entry that the write tests write: entry 1 of group 1.
const INDEX: u64 = 9;

fn vas_id() -> u64 {
    game_os_boot_vas_id("4.93").expect("the 4.93 boot vas id")
}

fn request(number: u64, r4: u64, r5: u64, r6: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs: [0, r4, r5, r6, 0, 0, 0, 0],
        pc: 0x8000_0000_0005_d2a0,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(9),
        time_base: 0,
    }
}

/// The 4.93 kernel's address space, selected: a 256 KB page table.
fn spaces() -> AddressSpaceState {
    let mut spaces = AddressSpaceState::default();
    spaces.apply(AddressSpaceChange::Constructed(AddressSpace {
        vas_id: vas_id(),
        htab_size_exp: 18,
        page_size_count: 2,
        page_shifts: 0x1014_0000_0000_0000,
        mapping: None,
    }));
    spaces.apply(AddressSpaceChange::Selected(vas_id()));
    spaces
}

fn refuse_stores(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

/// The 8 bytes at the value of the file's one word.
fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), OWNED_LEN)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

/// The page table storage, 2 MB of real mode memory, and a device that
/// owns the 8 bytes from real `owned`.
fn storage(owned: u64) -> GuestMemory {
    let mut mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x20_0000, "real mode", PageSize::Page64K),
        page_table_storage(),
    ])
    .expect("storage");
    mem.declare_unmodelled(FILE - 0x10, 0x1000).expect("span");
    let word = RegisterWord::known(u32::try_from(owned).expect("owned fits a word"));
    mem.declare_registers(&[(FILE, word)], refuse_stores)
        .expect("registers");
    mem.declare_register_owner(FILE, at_word).expect("owner");
    mem
}

/// Makes `d0` doubleword 0 of entry `index` of the table in `storage`.
fn put(storage: &mut GuestMemory, index: u64, d0: u64) {
    let range = ByteRange::new(
        GuestAddr::new(entry_address(PAGE_TABLE_STORAGE_BASE, index)),
        8,
    )
    .expect("range");
    storage
        .apply_commit(range, &d0.to_be_bytes())
        .expect("commit");
}

fn read(first: u64, storage: &GuestMemory) -> HypercallDisposition {
    read_entries(
        &request(READ_HTAB_ENTRIES, first, 0, 0),
        Some("4.93"),
        &spaces(),
        storage,
    )
}

fn write(d0: u64, storage: &GuestMemory) -> HypercallDisposition {
    write_entry(
        &request(WRITE_HTAB_ENTRY, INDEX, d0, D1),
        Some("4.93"),
        &spaces(),
        &LogicalSpeState::default(),
        &MemoryState::default(),
        &DeviceBusState::default(),
        storage,
    )
}

/// The refusal of `number` whose access `what` reaches the owned byte at
/// real `addr`.
fn owned(number: u64, what: &'static str, addr: u64) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::DeviceOwnedByte {
        number,
        unit: UnitId::new(1),
        pc: 0x8000_0000_0005_d2a0,
        what,
        addr,
        owner: FILE,
        owners: 1,
    })
}

#[test]
fn a_read_whose_entries_hold_an_owned_byte_refuses_at_that_byte() {
    // The device owns doubleword 1 of entry 6, the third of the four read.
    let addr = entry_address(PAGE_TABLE_STORAGE_BASE, 6) + 8;
    assert_eq!(
        read(4, &storage(addr)),
        owned(READ_HTAB_ENTRIES, "a page table read", addr)
    );
}

#[test]
fn a_read_past_the_owned_bytes_answers() {
    let addr = entry_address(PAGE_TABLE_STORAGE_BASE, 6) + 8;
    let d = read(7, &storage(addr));
    assert_eq!(
        d,
        HypercallDisposition::Answered(HypercallAnswer::lv1_status(0, [0; 7]))
    );
}

#[test]
fn a_write_whose_own_group_holds_an_owned_byte_refuses_at_that_byte() {
    let addr = entry_address(PAGE_TABLE_STORAGE_BASE, 12);
    assert_eq!(
        write(D0, &storage(addr)),
        owned(
            WRITE_HTAB_ENTRY,
            "a page table write's duplicate search",
            addr
        )
    );
}

#[test]
fn a_write_whose_other_group_holds_an_owned_byte_refuses_at_that_byte() {
    let other = other_group(INDEX, 18);
    let addr = entry_address(PAGE_TABLE_STORAGE_BASE, other + 3) + 4;
    assert_eq!(
        write(D0, &storage(addr)),
        owned(
            WRITE_HTAB_ENTRY,
            "a page table write's duplicate search",
            addr
        )
    );
}

#[test]
fn a_write_whose_groups_hold_no_owned_byte_writes_the_entry() {
    let addr = entry_address(PAGE_TABLE_STORAGE_BASE, 16);
    assert_writes_the_entry(&write(D0, &storage(addr)));
}

#[test]
fn a_write_whose_group_holds_an_owned_byte_only_in_a_doubleword_1_writes_the_entry() {
    // The duplicate search loads no doubleword 1.
    let addr = entry_address(PAGE_TABLE_STORAGE_BASE, 12) + 8;
    assert_writes_the_entry(&write(D0, &storage(addr)));
}

#[test]
fn a_write_whose_own_slot_holds_the_owned_byte_writes_the_entry() {
    // The duplicate search skips the written slot.
    let addr = entry_address(PAGE_TABLE_STORAGE_BASE, INDEX);
    assert_writes_the_entry(&write(D0, &storage(addr)));
}

#[test]
fn a_duplicate_in_the_own_group_answers_before_an_owned_byte_in_the_other_group() {
    // The search stops at the first duplicate, so it reads no byte of the
    // other group.
    let other = other_group(INDEX, 18);
    let mut storage = storage(entry_address(PAGE_TABLE_STORAGE_BASE, other));
    put(&mut storage, 10, D0);
    assert_eq!(write(D0, &storage), lv1_answer(WRITE_HTAB_DUPLICATE_R3));
}

#[test]
fn a_duplicate_in_the_own_group_answers_before_a_later_owned_byte_in_that_group() {
    // The search stops at entry 10, so it reads no byte of entry 12.
    let mut storage = storage(entry_address(PAGE_TABLE_STORAGE_BASE, 12));
    put(&mut storage, 10, D0);
    assert_eq!(write(D0, &storage), lv1_answer(WRITE_HTAB_DUPLICATE_R3));
}

#[test]
fn a_duplicate_in_the_other_group_answers_before_a_later_owned_byte_in_that_group() {
    // The entry that differs from D0 only in H is the duplicate, and the
    // search stops there.
    let other = other_group(INDEX, 18);
    let mut storage = storage(entry_address(PAGE_TABLE_STORAGE_BASE, other + 3));
    put(&mut storage, other + 1, D0 | PTE_H);
    assert_eq!(write(D0, &storage), lv1_answer(WRITE_HTAB_DUPLICATE_R3));
}

#[test]
fn a_write_whose_searched_groups_are_bordered_by_an_owned_byte_writes_the_entry() {
    // Entry 7 sits before the own group, and the entries before and after
    // the other group border it. The search reads none of them.
    let other = other_group(INDEX, 18);
    let borders = [7, other - 1, other + 8];
    assert_eq!(borders.len(), 3);
    for border in borders {
        let addr = entry_address(PAGE_TABLE_STORAGE_BASE, border);
        assert_writes_the_entry(&write(D0, &storage(addr)));
    }
}

/// Refusals at a byte that two register files own.
mod two_owners {
    use super::*;

    /// The second device's register word, above [`FILE`] in the same span.
    const SECOND_FILE: u64 = FILE + 0x100;

    /// [`storage`] with a second device that owns the same 8 bytes.
    fn shared_storage(owned: u64) -> GuestMemory {
        let mut mem = storage(owned);
        let word = RegisterWord::known(u32::try_from(owned).expect("owned fits a word"));
        mem.declare_registers(&[(SECOND_FILE, word)], refuse_stores)
            .expect("registers");
        mem.declare_register_owner(SECOND_FILE, at_word)
            .expect("owner");
        mem
    }

    fn shared(number: u64, what: &'static str, addr: u64) -> HypercallDisposition {
        HypercallDisposition::Refused(HypercallRefusal::DeviceOwnedByte {
            number,
            unit: UnitId::new(1),
            pc: 0x8000_0000_0005_d2a0,
            what,
            addr,
            owner: FILE,
            owners: 2,
        })
    }

    #[test]
    fn a_read_at_a_byte_two_files_own_names_the_lower_file_and_counts_both() {
        let addr = entry_address(PAGE_TABLE_STORAGE_BASE, 6) + 8;
        assert_eq!(
            read(4, &shared_storage(addr)),
            shared(READ_HTAB_ENTRIES, "a page table read", addr)
        );
    }

    #[test]
    fn the_refusal_at_a_byte_two_files_own_prints_the_owner_count_after_the_lower_file() {
        let addr = entry_address(PAGE_TABLE_STORAGE_BASE, 6) + 8;
        let HypercallDisposition::Refused(refusal) = read(4, &shared_storage(addr)) else {
            panic!("the read refuses");
        };
        assert_eq!(
            refusal.to_string(),
            format!(
                "hypercall 95 from UnitId(1) at pc 0x800000000005d2a0: a page table read reaches \
                 the byte at real 0x{addr:016x}, which the device of the register file at real \
                 0x{FILE:016x} owns (owners: 2)"
            )
        );
    }

    #[test]
    fn a_write_at_a_byte_two_files_own_names_the_lower_file_and_counts_both() {
        let addr = entry_address(PAGE_TABLE_STORAGE_BASE, 12);
        assert_eq!(
            write(D0, &shared_storage(addr)),
            shared(
                WRITE_HTAB_ENTRY,
                "a page table write's duplicate search",
                addr
            )
        );
    }
}

fn assert_writes_the_entry(d: &HypercallDisposition) {
    let HypercallDisposition::Answered(answer) = d else {
        panic!("the write refuses: {d:?}");
    };
    let mut bytes = D0.to_be_bytes().to_vec();
    bytes.extend_from_slice(&(D1 | PTE_M).to_be_bytes());
    let [Effect::SharedWriteIntent {
        range,
        bytes: payload,
        ..
    }] = answer.effects.as_slice()
    else {
        panic!("the write's effects: {:?}", answer.effects);
    };
    assert_eq!(
        range.start().raw(),
        entry_address(PAGE_TABLE_STORAGE_BASE, INDEX)
    );
    assert_eq!(payload.bytes(), bytes.as_slice());
}

//! The reader of a companion controller's periodic schedule, called on a
//! schedule in a mapped DMA window.

use std::collections::BTreeSet;

use cellgov_mem::{
    ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, PageSize, Region, RegisterStore,
    RegisterWord,
};
use cellgov_ps3_abi::hw::ohci::{
    ED_F, ED_HEAD_P_C, ED_HEAD_P_H, ED_K, HCFS_USB_RESET, HC_CONTROL_HCFS,
};

use super::super::{store_register, CONTROL, HCCA, INITIAL};
use super::*;

/// The window of the controller's schedule.
const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x2000,
};

/// The bus address of the HCCA, at the start of the window.
const HCCA_BUS: u32 = 0xC000_0000;

/// The bus address of the first ED of the tree, after the 256-byte HCCA.
const TREE: u32 = 0xC000_0100;

/// The number of EDs of the kernel's interrupt tree
/// [OFW-4.93 lv2_kernel a:0x800000000024EB24-0x800000000024EB4C].
const TREE_EDS: u32 = 63;

/// The index of the first leaf of the tree. Node `i` has the parent
/// `(i - 1) / 2`, so the 32 leaves are nodes 31 to 62.
const FIRST_LEAF: u32 = 31;

/// The HcHCCA word after the kernel's store of [`HCCA_BUS`].
const KNOWN_HCCA: RegisterWord = RegisterWord::known(HCCA_BUS);

fn put(mem: &mut GuestMemory, bus_address: u32, value: u32) {
    let real = WINDOW.real + u64::from(bus_address) - WINDOW.bus_address;
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    mem.apply_commit(range, &value.to_be_bytes()).unwrap();
}

/// The real address of the word at `bus_address` in [`WINDOW`].
fn real(bus_address: u32) -> u64 {
    WINDOW.real + u64::from(bus_address) - WINDOW.bus_address
}

/// The bus address of node `i` of the tree.
fn node(i: u32) -> u32 {
    TREE + 16 * i
}

/// Writes an ED at `at` with its four words.
fn ed(mem: &mut GuestMemory, at: u32, control: u32, tail: u32, head: u32, next: u32) {
    put(mem, at, control);
    put(mem, at + 4, tail);
    put(mem, at + 8, head);
    put(mem, at + 12, next);
}

fn memory_of(mem: &GuestMemory) -> CompanionMemory<'_> {
    CompanionMemory {
        dma: mem.dma_view(),
        bus: 1,
        device: 1,
    }
}

/// A memory with [`WINDOW`] mapped and an all-zero schedule.
fn mapped() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem
}

/// A memory that holds the kernel's schedule: 63 EDs with sKip set and
/// HeadP = TailP = 0, linked as a tree whose root NextED is 0. Each entry
/// of the interrupt table points to one leaf.
fn kernel_tree() -> GuestMemory {
    let mut mem = mapped();
    for i in 0..TREE_EDS {
        let next = if i == 0 { 0 } else { node((i - 1) / 2) };
        ed(&mut mem, node(i), ED_K, 0, 0, next);
    }
    for entry in 0..32 {
        put(&mut mem, HCCA_BUS + 4 * entry, node(FIRST_LEAF + entry));
    }
    mem
}

/// The real address of each word of the interrupt table and of each ED of
/// the tree.
fn tree_words() -> BTreeSet<u64> {
    let table = (0..32).map(|entry| real(HCCA_BUS + 4 * entry));
    let eds = (0..TREE_EDS * 4).map(|w| real(TREE + 4 * w));
    table.chain(eds).collect()
}

#[test]
fn the_kernel_tree_of_skipped_eds_is_idle_and_each_word_of_it_is_read() {
    let mem = kernel_tree();
    let read = walk_periodic(KNOWN_HCCA, memory_of(&mem)).unwrap();
    assert_eq!(read.len(), 32 + 4 * TREE_EDS as usize);
    assert_eq!(read, tree_words());
}

#[test]
fn an_ed_with_halted_set_or_head_p_equal_to_tail_p_is_idle() {
    let mut mem = kernel_tree();
    let leaf = node(FIRST_LEAF);
    let parent = node((FIRST_LEAF - 1) / 2);
    ed(
        &mut mem,
        leaf,
        0,
        0xC000_1000,
        0xC000_1100 | ED_HEAD_P_H,
        parent,
    );
    assert!(walk_periodic(KNOWN_HCCA, memory_of(&mem)).is_ok());
    // HeadP holds toggleCarry and TailP holds a low bit; the compare
    // reads bits 31:4 only.
    ed(
        &mut mem,
        leaf,
        0,
        0xC000_1008,
        0xC000_1000 | ED_HEAD_P_C,
        parent,
    );
    assert!(walk_periodic(KNOWN_HCCA, memory_of(&mem)).is_ok());
}

#[test]
fn an_ed_with_skip_and_halted_clear_and_head_p_unequal_to_tail_p_is_refused() {
    let mut mem = kernel_tree();
    let leaf = node(FIRST_LEAF + 5);
    let parent = node((FIRST_LEAF + 5 - 1) / 2);
    ed(&mut mem, leaf, 0, 0xC000_1010, 0xC000_1000, parent);
    assert_eq!(
        walk_periodic(KNOWN_HCCA, memory_of(&mem)),
        Err(WalkRefusal::ActiveEd { ed: leaf })
    );
}

#[test]
fn an_isochronous_ed_behind_the_tree_root_is_walked() {
    let mut mem = kernel_tree();
    let iso = node(TREE_EDS);
    ed(&mut mem, node(0), ED_K, 0, 0, iso);
    ed(&mut mem, iso, ED_F | ED_K, 0, 0, 0);
    let read = walk_periodic(KNOWN_HCCA, memory_of(&mem)).unwrap();
    assert!((0..4).all(|w| read.contains(&real(iso + 4 * w))));
    ed(&mut mem, iso, ED_F, 0xC000_1010, 0xC000_1000, 0);
    assert_eq!(
        walk_periodic(KNOWN_HCCA, memory_of(&mem)),
        Err(WalkRefusal::ActiveEd { ed: iso })
    );
}

#[test]
fn a_path_that_reaches_an_ed_twice_is_refused_as_a_cycle() {
    let mut mem = kernel_tree();
    ed(&mut mem, node(0), ED_K, 0, 0, node(1));
    // Entry 0 reaches leaf 31, then nodes 15, 7, 3, 1 and 0, then node 1.
    assert_eq!(
        walk_periodic(KNOWN_HCCA, memory_of(&mem)),
        Err(WalkRefusal::Cycle { ed: node(1) })
    );
}

#[test]
fn a_pointer_outside_the_dma_windows_is_refused_with_its_bus_address() {
    let mut mem = kernel_tree();
    put(&mut mem, HCCA_BUS + 4 * 5, 0xD000_0000);
    assert_eq!(
        walk_periodic(KNOWN_HCCA, memory_of(&mem)),
        Err(WalkRefusal::OutsideWindows {
            bus_address: 0xD000_0000
        })
    );
    let mem = kernel_tree();
    let elsewhere = RegisterWord::known(0xD000_0000);
    assert_eq!(
        walk_periodic(elsewhere, memory_of(&mem)),
        Err(WalkRefusal::OutsideWindows {
            bus_address: 0xD000_0000
        })
    );
}

#[test]
fn an_hcca_with_an_unknown_bit_above_bit_7_is_refused() {
    let mem = kernel_tree();
    let unknown = RegisterWord {
        value: HCCA_BUS,
        known: !0x100,
    };
    assert_eq!(
        walk_periodic(unknown, memory_of(&mem)),
        Err(WalkRefusal::UnknownHcca)
    );
    let low_unknown = RegisterWord {
        value: HCCA_BUS,
        known: !0xFF,
    };
    assert_eq!(
        walk_periodic(low_unknown, memory_of(&mem)),
        Ok(tree_words())
    );
}

#[test]
fn each_ed_pointer_ignores_its_low_four_bits() {
    let mut mem = kernel_tree();
    for entry in 0..32 {
        put(
            &mut mem,
            HCCA_BUS + 4 * entry,
            node(FIRST_LEAF + entry) | 0xF,
        );
    }
    ed(&mut mem, node(1), ED_K, 0, 0, node(0) | 0x9);
    assert_eq!(walk_periodic(KNOWN_HCCA, memory_of(&mem)), Ok(tree_words()));
}

#[test]
fn an_empty_interrupt_table_reads_only_the_table() {
    let mem = mapped();
    let read = walk_periodic(KNOWN_HCCA, memory_of(&mem)).unwrap();
    let table: BTreeSet<u64> = (0..32).map(|entry| real(HCCA_BUS + 4 * entry)).collect();
    assert_eq!(read, table);
}

/// A memory whose entry 0 reaches a chain of `eds` skipped EDs.
fn chain(eds: u32) -> GuestMemory {
    let mut mem = mapped();
    for i in 0..eds {
        let next = if i + 1 == eds { 0 } else { node(i + 1) };
        ed(&mut mem, node(i), ED_K, 0, 0, next);
    }
    put(&mut mem, HCCA_BUS, node(0));
    mem
}

#[test]
fn a_schedule_of_more_than_the_limit_of_eds_is_refused() {
    let limit = ED_WALK_LIMIT as u32;
    let at_limit = chain(limit);
    let read = walk_periodic(KNOWN_HCCA, memory_of(&at_limit)).unwrap();
    assert_eq!(read.len(), 32 + 4 * ED_WALK_LIMIT);
    let over = chain(limit + 1);
    assert_eq!(
        walk_periodic(KNOWN_HCCA, memory_of(&over)),
        Err(WalkRefusal::TooManyEds)
    );
}

#[test]
fn a_chain_of_twice_the_eds_of_the_kernel_tree_is_walked() {
    let mem = chain(2 * TREE_EDS);
    let read = walk_periodic(KNOWN_HCCA, memory_of(&mem)).unwrap();
    assert_eq!(read.len(), 32 + 4 * 2 * TREE_EDS as usize);
}

#[test]
fn a_chain_of_the_limit_of_eds_that_every_entry_reaches_counts_each_ed_once() {
    let mut mem = chain(ED_WALK_LIMIT as u32);
    for entry in 1..32 {
        put(&mut mem, HCCA_BUS + 4 * entry, node(0));
    }
    let read = walk_periodic(KNOWN_HCCA, memory_of(&mem)).unwrap();
    assert_eq!(read.len(), 32 + 4 * ED_WALK_LIMIT);
}

/// A memory of `eds` skipped EDs in two chains. Entry 0 reaches the first
/// half of the limit of them, and entry 1 reaches the rest.
fn two_chains(eds: u32) -> GuestMemory {
    let first = ED_WALK_LIMIT as u32 / 2;
    let mut mem = mapped();
    for i in 0..eds {
        let last = i + 1 == first || i + 1 == eds;
        let next = if last { 0 } else { node(i + 1) };
        ed(&mut mem, node(i), ED_K, 0, 0, next);
    }
    put(&mut mem, HCCA_BUS, node(0));
    put(&mut mem, HCCA_BUS + 4, node(first));
    mem
}

#[test]
fn eds_over_the_limit_split_across_two_entries_are_refused() {
    let limit = ED_WALK_LIMIT as u32;
    let at_limit = two_chains(limit);
    let read = walk_periodic(KNOWN_HCCA, memory_of(&at_limit)).unwrap();
    assert_eq!(read.len(), 32 + 4 * ED_WALK_LIMIT);
    let over = two_chains(limit + 1);
    assert_eq!(
        walk_periodic(KNOWN_HCCA, memory_of(&over)),
        Err(WalkRefusal::TooManyEds)
    );
}

fn own(value: u32) -> RegisterStore {
    RegisterStore {
        value,
        own: u32::MAX,
    }
}

#[test]
fn an_aligned_hcca_store_gives_a_walkable_word_and_a_store_with_a_low_bit_does_not() {
    let mem = kernel_tree();
    let mut words = INITIAL;
    words[CONTROL] = RegisterWord {
        value: HCFS_USB_RESET,
        known: HC_CONTROL_HCFS,
    };
    assert!(store_register::<0>(
        &mut words,
        HCCA,
        own(HCCA_BUS),
        mem.dma_view()
    ));
    assert_eq!(words[HCCA], KNOWN_HCCA);
    assert_eq!(
        walk_periodic(words[HCCA], memory_of(&mem)),
        Ok(tree_words())
    );
    assert!(store_register::<0>(
        &mut words,
        HCCA,
        own(HCCA_BUS | 0x80),
        mem.dma_view()
    ));
    assert_eq!(
        walk_periodic(words[HCCA], memory_of(&mem)),
        Err(WalkRefusal::UnknownHcca)
    );
}

#[test]
fn a_mapped_word_with_no_backing_region_is_refused_as_unbacked() {
    let mut mem = kernel_tree();
    // The memory's only region ends at real 0x4000.
    let unbacked = DmaWindow {
        bus_address: 0xD000_0000,
        real: 0x8000,
        length: 0x1000,
        ..WINDOW
    };
    mem.apply_dma_window_change(DmaWindowChange::Map(unbacked))
        .unwrap();
    put(&mut mem, HCCA_BUS + 4 * 5, 0xD000_0000);
    assert_eq!(
        walk_periodic(KNOWN_HCCA, memory_of(&mem)),
        Err(WalkRefusal::Unbacked {
            bus_address: 0xD000_0000,
            real: 0x8000
        })
    );
}

//! The start of a companion controller: the kernel's HcControl store that
//! moves the controller from USBRESET to USBOPERATIONAL, driven after the
//! kernel's earlier stores to the file.

use cellgov_mem::{
    ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, Line, OwnedBytes, PageSize,
    Region, RegisterChange, RegisterStore, RegisterWord,
};
use cellgov_ps3_abi::hw::ohci::{
    ED_K, HCFS_USB_OPERATIONAL, HCFS_USB_RESET, HCFS_USB_SUSPEND, HC_COMMAND_STATUS_BLF,
    HC_COMMAND_STATUS_CLF, HC_COMMAND_STATUS_HCR, HC_CONTROL_HCFS, HC_CONTROL_IR, HC_CONTROL_RWC,
    HC_CONTROL_RWE, HC_INTERRUPT_FNO, HC_INTERRUPT_RHSC, HC_INTERRUPT_SF, OHCI_CONTROLLERS,
};

use super::{
    owned, record, request, rule_of, store_register, COMMAND, CONTROL, DISABLE, ENABLE, HCCA,
    INITIAL, LIST_BITS, OWNED, RECORD, STATUS, WORDS,
};

/// The window of the controller's schedule, for device 1 of bus 1, the
/// first row of the controller table.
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

/// The word that the kernel stores to HcInterruptEnable before the start:
/// MIE and the enables of SO, WDH, UE and RHSC
/// [OFW-4.93 lv2_kernel a:0x800000000024ECC8].
const KERNEL_ENABLES: u32 = 0x8000_0053;

/// The bits that the kernel's ori sets in the loaded HcControl word before
/// the start [OFW-4.93 lv2_kernel a:0x800000000024ECD0].
const START_BITS: u32 = 0xBF;

/// The owned bytes from HccaFrameNumber to the end of the reserved area.
///
/// [OHCI p:34 s:4.4.1] HccaFrameNumber is at 80h, and the 116 bytes reserved for HC are at 88h, so the area ends at FCh.
const OWNED_BYTES: u64 = 0xFC - 0x80;

/// The real address of the word at `bus_address` in [`WINDOW`].
fn real(bus_address: u32) -> u64 {
    WINDOW.real + u64::from(bus_address) - WINDOW.bus_address
}

fn put(mem: &mut GuestMemory, bus_address: u32, value: u32) {
    let range = ByteRange::new(GuestAddr::new(real(bus_address)), 4).unwrap();
    mem.apply_commit(range, &value.to_be_bytes()).unwrap();
}

/// The bus address of node `i` of the tree.
fn node(i: u32) -> u32 {
    TREE + 16 * i
}

/// A memory with `window` mapped and an all-zero schedule.
fn mapped(window: DmaWindow) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(window))
        .unwrap();
    mem
}

/// A memory that holds the kernel's schedule in [`WINDOW`] ([`tree_in`]).
pub(super) fn kernel_tree() -> GuestMemory {
    tree_in(WINDOW)
}

/// A memory that holds the kernel's schedule: 63 EDs with sKip set and
/// HeadP = TailP = 0, linked as a tree. Each entry of the interrupt table
/// points to one leaf. `window` maps the schedule at the bus and real
/// addresses of [`WINDOW`].
fn tree_in(window: DmaWindow) -> GuestMemory {
    let mut mem = mapped(window);
    for i in 0..TREE_EDS {
        let next = if i == 0 { 0 } else { node((i - 1) / 2) };
        let at = node(i);
        put(&mut mem, at, ED_K);
        put(&mut mem, at + 12, next);
    }
    for entry in 0..32 {
        put(&mut mem, HCCA_BUS + 4 * entry, node(31 + entry));
    }
    mem
}

/// The real address of each word of the interrupt table and of each ED of
/// the tree.
fn tree_words() -> std::collections::BTreeSet<u64> {
    let table = (0..32).map(|entry| real(HCCA_BUS + 4 * entry));
    let eds = (0..TREE_EDS * 4).map(|w| real(TREE + 4 * w));
    table.chain(eds).collect()
}

pub(super) fn own(value: u32) -> RegisterStore {
    RegisterStore {
        value,
        own: u32::MAX,
    }
}

fn apply(mem: &GuestMemory, words: &mut [RegisterWord; WORDS], index: usize, store: RegisterStore) {
    assert!(
        store_register::<0>(words, index, store, mem.dma_view()),
        "store to {index}"
    );
}

/// The words after the kernel's stores before the start: the software
/// reset, the store of USBRESET that passes InterruptRouting and
/// RemoteWakeupConnected back, the HcHCCA store and the enable store.
pub(super) fn before_start(mem: &GuestMemory) -> [RegisterWord; WORDS] {
    let mut words = INITIAL;
    apply(mem, &mut words, COMMAND, own(HC_COMMAND_STATUS_HCR));
    let reset = RegisterStore {
        value: 0,
        own: !(HC_CONTROL_IR | HC_CONTROL_RWC),
    };
    apply(mem, &mut words, CONTROL, reset);
    apply(mem, &mut words, HCCA, own(HCCA_BUS));
    apply(mem, &mut words, ENABLE, own(KERNEL_ENABLES));
    words
}

/// The kernel's start store: the loaded HcControl word with
/// [`START_BITS`] set. The code sets each known bit and each bit of the
/// ori itself, and passes each other bit back.
pub(super) fn start_of(words: &[RegisterWord; WORDS]) -> RegisterStore {
    let control = words[CONTROL];
    RegisterStore {
        value: control.value | START_BITS,
        own: control.known | START_BITS,
    }
}

fn start(mem: &GuestMemory, words: &mut [RegisterWord; WORDS]) -> bool {
    let store = start_of(words);
    store_register::<0>(words, CONTROL, store, mem.dma_view())
}

#[test]
fn the_kernel_start_enters_usboperational_with_its_list_bits_and_keeps_interrupt_routing() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    assert!(start(&mem, &mut words));
    let control = words[CONTROL];
    assert_eq!(control.known & HC_CONTROL_HCFS, HC_CONTROL_HCFS);
    assert_eq!(control.value & HC_CONTROL_HCFS, HCFS_USB_OPERATIONAL);
    assert_eq!(control.known & LIST_BITS, LIST_BITS);
    assert_eq!(control.value & LIST_BITS, LIST_BITS);
    assert_eq!(control.known & HC_CONTROL_IR, 0);
}

#[test]
fn the_start_records_each_word_of_the_walk() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    assert!(start(&mem, &mut words));
    let mut expected = INITIAL;
    record::clear_record(&mut expected);
    assert!(record::record_walk(&mut expected, &tree_words()));
    assert_eq!(words[RECORD..OWNED], expected[RECORD..OWNED]);
}

#[test]
fn the_start_owns_the_hcca_bytes_at_the_real_address_of_hc_hcca() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    assert_eq!(owned(&words), OwnedBytes::Nothing);
    assert!(start(&mem, &mut words));
    let bytes = ByteRange::new(GuestAddr::new(real(HCCA_BUS) + 0x80), OWNED_BYTES).unwrap();
    assert_eq!(owned(&words), OwnedBytes::Range(bytes));
}

#[test]
fn the_start_makes_the_frame_sources_unknown_and_leaves_the_line_low() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    let frame = HC_INTERRUPT_SF | HC_INTERRUPT_FNO;
    assert_eq!(words[STATUS].known & frame, frame);
    assert!(start(&mem, &mut words));
    assert_eq!(words[STATUS].known & frame, 0);
    assert_eq!(request(&words), Line::Low);
}

#[test]
fn a_start_while_a_frame_source_is_enabled_is_refused() {
    let mem = kernel_tree();
    assert!(start(&mem, &mut before_start(&mem)));
    for source in [HC_INTERRUPT_SF, HC_INTERRUPT_FNO] {
        let mut words = before_start(&mem);
        apply(&mem, &mut words, ENABLE, own(source));
        let before = words;
        assert!(!start(&mem, &mut words), "source {source:#x}");
        assert_eq!(words, before);
    }
}

#[test]
fn a_start_while_an_enabled_source_has_no_known_0_status_bit_is_refused() {
    let mem = kernel_tree();
    let mut unknown = before_start(&mem);
    unknown[STATUS].known &= !HC_INTERRUPT_RHSC;
    let mut pending = before_start(&mem);
    pending[STATUS].value |= HC_INTERRUPT_RHSC;
    for (name, mut words) in [("unknown", unknown), ("known 1", pending)] {
        let before = words;
        assert!(!start(&mem, &mut words), "{name}");
        assert_eq!(words, before);
    }
}

#[test]
fn a_start_while_a_frame_source_enable_is_not_a_known_0_is_refused() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    words[ENABLE].known &= !HC_INTERRUPT_SF;
    let before = words;
    assert!(!start(&mem, &mut words));
    assert_eq!(words, before);
}

#[test]
fn a_start_while_a_reset_or_list_filled_bit_is_not_a_known_0_is_refused() {
    let mem = kernel_tree();
    assert!(start(&mem, &mut before_start(&mem)));
    let bits = [
        HC_COMMAND_STATUS_HCR,
        HC_COMMAND_STATUS_CLF,
        HC_COMMAND_STATUS_BLF,
    ];
    for bit in bits {
        let mut unknown = before_start(&mem);
        unknown[COMMAND].known &= !bit;
        assert!(!start(&mem, &mut unknown), "unknown {bit:#x}");
        let mut set = before_start(&mem);
        set[COMMAND].value |= bit;
        assert!(!start(&mem, &mut set), "known 1 {bit:#x}");
    }
}

#[test]
fn a_start_from_a_known_state_other_than_usbreset_is_refused() {
    let mem = kernel_tree();
    for state in [HCFS_USB_SUSPEND, HCFS_USB_OPERATIONAL] {
        let mut words = before_start(&mem);
        words[CONTROL].value |= state;
        let control = words[CONTROL];
        let value = (control.value & !HC_CONTROL_HCFS) | (START_BITS & !HC_CONTROL_HCFS);
        let store = RegisterStore {
            value: value | HCFS_USB_OPERATIONAL,
            own: control.known | START_BITS,
        };
        let before = words;
        assert!(
            !store_register::<0>(&mut words, CONTROL, store, mem.dma_view()),
            "state {state:#x}"
        );
        assert_eq!(words, before);
    }
}

#[test]
fn a_start_from_an_unknown_functional_state_is_refused() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    words[CONTROL].known &= !HC_CONTROL_HCFS;
    let control = words[CONTROL];
    let store = RegisterStore {
        value: control.value | START_BITS,
        own: control.known | START_BITS | HC_CONTROL_HCFS,
    };
    let before = words;
    assert!(!store_register::<0>(
        &mut words,
        CONTROL,
        store,
        mem.dma_view()
    ));
    assert_eq!(words, before);
}

#[test]
fn a_start_over_an_ed_that_can_retire_a_td_is_refused() {
    let mut mem = kernel_tree();
    assert!(start(&mem, &mut before_start(&mem)));
    put(&mut mem, node(31), 0);
    put(&mut mem, node(31) + 8, 0xC000_1000);
    let mut words = before_start(&mem);
    let before = words;
    assert!(!start(&mem, &mut words));
    assert_eq!(words, before);
}

#[test]
fn a_start_is_refused_unless_the_window_maps_each_word_of_the_owned_hcca_bytes() {
    // Each table entry is 0, so the walk reads the table only. The owned
    // bytes end at 0xFC, so their last word starts at 0xF8.
    for (length, starts) in [(0x80, false), (0xF8, false), (0xFC, true)] {
        let mem = mapped(DmaWindow { length, ..WINDOW });
        let mut words = before_start(&mem);
        assert_eq!(start(&mem, &mut words), starts, "length {length:#x}");
        let owns = owned(&words) != OwnedBytes::Nothing;
        assert_eq!(owns, starts, "length {length:#x}");
    }
}

#[test]
fn a_start_whose_owned_hcca_bytes_map_to_two_runs_of_real_bytes_is_refused() {
    for (second_real, starts) in [(WINDOW.real + 0x80, true), (0x3000, false)] {
        let mut mem = mapped(DmaWindow {
            length: 0x80,
            ..WINDOW
        });
        let second = DmaWindow {
            bus_address: WINDOW.bus_address + 0x80,
            real: second_real,
            length: 0x100,
            ..WINDOW
        };
        mem.apply_dma_window_change(DmaWindowChange::Map(second))
            .unwrap();
        let mut words = before_start(&mem);
        assert_eq!(start(&mem, &mut words), starts, "real {second_real:#x}");
    }
}

#[test]
fn a_start_whose_hcca_has_an_unknown_low_bit_is_refused() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    words[HCCA].known &= !1;
    let before = words;
    assert!(!start(&mem, &mut words));
    assert_eq!(words, before);
}

#[test]
fn a_second_start_keeps_the_named_hcca_and_a_start_at_another_hcca_is_refused() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    assert!(start(&mem, &mut words));
    let first = owned(&words);
    let reset = RegisterStore {
        value: 0,
        own: !(HC_CONTROL_IR | HC_CONTROL_RWC),
    };
    let mut again = words;
    apply(&mem, &mut again, COMMAND, own(HC_COMMAND_STATUS_HCR));
    apply(&mem, &mut again, CONTROL, reset);
    let mut moved = again;
    apply(&mem, &mut again, HCCA, own(HCCA_BUS));
    apply(&mem, &mut again, ENABLE, own(KERNEL_ENABLES));
    assert!(start(&mem, &mut again));
    assert_eq!(owned(&again), first);
    apply(&mem, &mut moved, HCCA, own(HCCA_BUS + 0x1000));
    apply(&mem, &mut moved, ENABLE, own(KERNEL_ENABLES));
    let before = moved;
    assert!(!start(&mem, &mut moved));
    assert_eq!(moved, before);
    assert_eq!(owned(&moved), first);
}

#[test]
fn a_start_whose_schedule_holds_an_ed_in_the_owned_hcca_bytes_is_refused() {
    let tree = kernel_tree();
    assert!(start(&tree, &mut before_start(&tree)));
    // Entry 0 leads to an idle ED inside the bytes from HccaFrameNumber to
    // the end of the reserved area, which the running controller writes.
    for offset in [0x80, 0xF0] {
        let mut mem = kernel_tree();
        let ed = HCCA_BUS + offset;
        put(&mut mem, ed, ED_K);
        put(&mut mem, HCCA_BUS, ed);
        let mut words = before_start(&mem);
        let before = words;
        assert!(!start(&mem, &mut words), "offset {offset:#x}");
        assert_eq!(words, before);
    }
}

#[test]
fn a_start_that_sets_a_bit_outside_the_list_bits_and_the_state_is_refused() {
    let mem = kernel_tree();
    assert!(start(&mem, &mut before_start(&mem)));
    for bit in [HC_CONTROL_IR, HC_CONTROL_RWC, HC_CONTROL_RWE] {
        let mut words = before_start(&mem);
        let store = start_of(&words);
        let set = RegisterStore {
            value: store.value | bit,
            own: store.own | bit,
        };
        let before = words;
        assert!(
            !store_register::<0>(&mut words, CONTROL, set, mem.dma_view()),
            "bit {bit:#x}"
        );
        assert_eq!(words, before);
    }
}

#[test]
fn a_start_that_passes_interrupt_routing_back_is_accepted_whatever_the_passed_value() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    let store = start_of(&words);
    assert_eq!(store.own & HC_CONTROL_IR, 0);
    let passed = RegisterStore {
        value: store.value | HC_CONTROL_IR,
        own: store.own,
    };
    assert!(store_register::<0>(
        &mut words,
        CONTROL,
        passed,
        mem.dma_view()
    ));
    assert_eq!(words[CONTROL].known & HC_CONTROL_IR, 0);
}

#[test]
fn a_start_keeps_the_state_of_a_known_bit_that_it_passes_back() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    words[CONTROL] = RegisterWord {
        value: words[CONTROL].value | HC_CONTROL_IR,
        known: words[CONTROL].known | HC_CONTROL_IR,
    };
    let kernel = start_of(&words);
    let store = RegisterStore {
        value: kernel.value,
        own: kernel.own & !HC_CONTROL_IR,
    };
    assert!(store_register::<0>(
        &mut words,
        CONTROL,
        store,
        mem.dma_view()
    ));
    let control = words[CONTROL];
    assert_eq!(control.value & !store.own, HC_CONTROL_IR);
    assert_eq!(control.known & HC_CONTROL_IR, HC_CONTROL_IR);
}

#[test]
fn the_start_owns_hcca_bytes_above_4_gib_by_both_halves_of_their_real_address() {
    const HIGH: u64 = 0x1_0000_0000;
    let window = DmaWindow {
        real: HIGH + 0x1000,
        ..WINDOW
    };
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(HIGH, 0x4000, "high", PageSize::Page4K)])
            .unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(window))
        .unwrap();
    let mut put_high = |bus_address: u32, value: u32| {
        let at = window.real + u64::from(bus_address) - window.bus_address;
        let range = ByteRange::new(GuestAddr::new(at), 4).unwrap();
        mem.apply_commit(range, &value.to_be_bytes()).unwrap();
    };
    for i in 0..TREE_EDS {
        let next = if i == 0 { 0 } else { node((i - 1) / 2) };
        put_high(node(i), ED_K);
        put_high(node(i) + 12, next);
    }
    for entry in 0..32 {
        put_high(HCCA_BUS + 4 * entry, node(31 + entry));
    }
    let mut words = before_start(&mem);
    assert!(start(&mem, &mut words));
    let bytes = ByteRange::new(GuestAddr::new(window.real + 0x80), OWNED_BYTES).unwrap();
    assert_eq!(owned(&words), OwnedBytes::Range(bytes));
}

#[test]
fn the_rule_of_the_second_controller_starts_over_the_windows_of_its_own_device() {
    let second = OHCI_CONTROLLERS[1];
    assert_ne!(second.device, WINDOW.device);
    let rule = rule_of(second.firmware, second.bus, second.device).expect("a shipped row");
    let own_device = tree_in(DmaWindow {
        bus: second.bus,
        device: second.device,
        ..WINDOW
    });
    let first_device = kernel_tree();
    for (mem, starts) in [(&own_device, true), (&first_device, false)] {
        let mut words = before_start(mem);
        let store = start_of(&words);
        let started = rule(&mut words, CONTROL, store, mem.dma_view());
        assert_eq!(started, starts, "starts {starts}");
    }
    assert!(rule_of(second.firmware, second.bus, second.device + 1).is_none());
}

#[test]
fn a_window_change_of_a_started_controllers_device_is_refused_until_a_reset_stops_it() {
    let mem = kernel_tree();
    let mut words = before_start(&mem);
    assert!(start(&mem, &mut words));
    // With each walked source disabled, the walk alone lets the change
    // settle.
    apply(&mem, &mut words, DISABLE, own(record::WALKED_SOURCES));
    let expiry = record::expiry_of("4.93", WINDOW.bus, WINDOW.device).expect("a shipped row");
    let change = RegisterChange {
        ended: &[1],
        written: &[],
        remapped: &[(WINDOW.bus, WINDOW.device)],
    };
    let mut after = words;
    assert!(!expiry(&mut after, &change));
    let mut in_reset = words;
    in_reset[CONTROL] = RegisterWord::known(HCFS_USB_RESET);
    assert!(expiry(&mut in_reset, &change));
    let mut unowned = INITIAL;
    unowned[CONTROL] = RegisterWord::known(HCFS_USB_OPERATIONAL);
    assert!(expiry(&mut unowned, &change));
    // The software reset moves to USBSUSPEND, where the controller writes
    // no HCCA byte.
    apply(&mem, &mut words, COMMAND, own(HC_COMMAND_STATUS_HCR));
    let mut after = words;
    assert!(expiry(&mut after, &change));
    assert_eq!(after, words);
}

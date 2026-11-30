//! The walk record: the known 0s of the interrupt sources that the walks
//! of the schedules support hold only while no write changes a byte that
//! a walk read.

use std::cell::RefCell;
use std::collections::BTreeSet;

use cellgov_mem::{
    ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, RegisterChange, RegisterStore,
    RegisterWord,
};
use cellgov_ps3_abi::hw::ehci::{
    LINK_TERMINATE, PERIODICLISTBASE_RESERVED_BITS, USBCMD_PARK_BITS, USBCMD_RESET_VALUE,
    USBINTR_RESET_VALUE, USBSTS_RESET_VALUE,
};

use super::periodic_enable_rule_tests::{
    enable, frame_list, put, queue_head, running_words, FRAME_LIST, HALTED_TOKEN, KERNEL_ENABLE,
    QH, QHS, START_UNKNOWN, WINDOW,
};
use super::{
    apply_store, expire_walk, record_walk, recorded, test_memory, ControllerMemory, ASYNC, CMD,
    INTR, PERIODIC, RECORD_SLOTS, STS, WORDS,
};

/// [EHCI p:20 s:2.3.1] Bit 0 of USBCMD is Run/Stop.
const RUN_STOP: u32 = 0x01;

/// [EHCI p:21 s:2.3.2] Bit 12 of USBSTS is HCHalted.
const HCHALTED: u32 = 0x1000;

/// A second window of the controller, over the real memory after
/// [`WINDOW`], that holds the asynchronous schedule.
const ASYNC_WINDOW: DmaWindow = DmaWindow {
    bus_address: 0xC100_0000,
    real: 0x3000,
    length: 0x1000,
    ..WINDOW
};

/// [OFW-4.93 lv2_kernel a:0x8000000000245EC0-0x8000000000245ED8] The kernel stores r11 = 23 to USBINTR after the periodic enable.
const KERNEL_INTERRUPTS: u32 = 0x17;

/// [EHCI p:21 s:2.3.2] USBINT, USBERRINT and Host System Error: bits 0, 1 and 4 of USBSTS.
const WALKED: u32 = 0x13;

/// [OFW-4.93 lv2_kernel a:0x8000000000245EBC-0x8000000000245EC8] The kernel's start store: lis r0,0x2; ori r0,r0,0xb29; stw r0,0(r10).
const KERNEL_START: u32 = 0x0002_0B29;

/// The number of frame list entries that the kernel's enable selects:
/// Frame List Size 10b [EHCI p:19 s:2.3.1].
const KERNEL_ENTRIES: u64 = 256;

/// The words after the code's own store of `value` to USBINTR over `mem`,
/// or `None` when the rule refuses it.
fn interrupts(
    mut words: [RegisterWord; WORDS],
    mem: &GuestMemory,
    value: u32,
) -> Option<[RegisterWord; WORDS]> {
    let store = RegisterStore {
        value,
        own: u32::MAX,
    };
    apply_store("4.93", &[], &[], &mut words, INTR, store, test_memory(mem)).then_some(words)
}

/// The kernel's frame list over [`WINDOW`], and the words after its
/// periodic enable over it.
fn enabled() -> (GuestMemory, [RegisterWord; WORDS]) {
    let mem = frame_list(LINK_TERMINATE);
    let words = enable(running_words(), &mem, KERNEL_ENABLE).expect("the enable lands");
    (mem, words)
}

fn real(window: DmaWindow, bus_address: u32) -> u64 {
    window.real + u64::from(bus_address) - window.bus_address
}

/// The expiry of the controller of bus 1 device 1 for a write of 4 bytes
/// at `real`.
fn expire_write(words: &mut [RegisterWord; WORDS], real: u64) -> bool {
    let written = [ByteRange::new(GuestAddr::new(real), 4).unwrap()];
    let change = RegisterChange {
        ended: &[1],
        written: &written,
        remapped: &[],
    };
    expire_walk::<0>(words, &change)
}

/// The start and the length of each range that the record holds.
fn ranges(words: &[RegisterWord; WORDS]) -> Vec<(u64, u64)> {
    recorded(words)
        .map(|r| (r.start().raw(), r.length()))
        .collect()
}

/// The ranges that the walk of the halted queue head at `at` of `window`
/// reads: the link and the characteristics, then the overlay token.
fn queue_head_ranges(window: DmaWindow, at: u32) -> [(u64, u64); 2] {
    let base = real(window, at);
    [(base, 8), (base + 0x18, 4)]
}

#[test]
fn the_periodic_enable_records_the_entries_and_the_queue_head_words_that_it_read() {
    let (_, words) = enabled();
    let mut expected: Vec<(u64, u64)> = (0..8)
        .flat_map(|i| queue_head_ranges(WINDOW, QHS + i * QH))
        .collect();
    expected.push((real(WINDOW, FRAME_LIST), KERNEL_ENTRIES * 4));
    assert_eq!(expected.len(), 17);
    assert_eq!(ranges(&words), expected);
}

#[test]
fn the_start_of_the_asynchronous_schedule_records_the_words_of_its_queue_head() {
    let mut mem = frame_list(LINK_TERMINATE);
    let list = QHS + 0x400;
    queue_head(&mut mem, list, list | 2, 0x8000, HALTED_TOKEN);
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    words[CMD] = RegisterWord {
        value: USBCMD_RESET_VALUE,
        known: !USBCMD_PARK_BITS,
    };
    words[STS] = RegisterWord::known(USBSTS_RESET_VALUE);
    words[INTR] = RegisterWord::known(USBINTR_RESET_VALUE);
    words[ASYNC] = RegisterWord::known(list);
    let store = RegisterStore {
        value: KERNEL_START,
        own: u32::MAX,
    };
    assert!(apply_store(
        "4.93",
        &[],
        &[],
        &mut words,
        CMD,
        store,
        test_memory(&mem)
    ));
    assert_eq!(ranges(&words), queue_head_ranges(WINDOW, list));
}

#[test]
fn a_write_to_an_unread_byte_of_a_walked_window_keeps_the_walk() {
    let (mem, words) = enabled();
    let words = interrupts(words, &mem, KERNEL_INTERRUPTS).expect("the store lands");
    // Word 8 of the first queue head, the word before the walked entries,
    // the word after them, and the last word of the window.
    let unread = [
        real(WINDOW, QHS + 0x20),
        real(WINDOW, FRAME_LIST) - 4,
        real(WINDOW, FRAME_LIST) + KERNEL_ENTRIES * 4,
        WINDOW.real + WINDOW.length - 4,
    ];
    assert_eq!(unread.len(), 4);
    for at in unread {
        let mut after = words;
        assert!(expire_write(&mut after, at), "{at:#x}");
        assert_eq!(after, words, "{at:#x}");
    }
}

#[test]
fn a_write_to_a_recorded_byte_makes_the_walked_sources_unknown() {
    let (mem, words) = enabled();
    assert_eq!(words[STS].known & WALKED, WALKED);
    let mut forgotten = words;
    expire_write(&mut forgotten, real(WINDOW, FRAME_LIST) + 0x3C);
    assert_eq!(interrupts(forgotten, &mem, KERNEL_INTERRUPTS), None);
    let disabled = interrupts(forgotten, &mem, 0).expect("the store lands");
    assert_eq!(disabled[STS].known & WALKED, 0);
    assert_eq!(disabled[STS].known | WALKED | HCHALTED, words[STS].known);
    assert_eq!(recorded(&disabled).count(), 0);
}

#[test]
fn a_forgotten_walk_changes_no_bit_but_the_ones_it_makes_unknown() {
    let (_, words) = enabled();
    let mut dirty = words;
    let all = RegisterWord {
        value: u32::MAX,
        known: u32::MAX,
    };
    dirty[STS] = all;
    dirty[CMD] = all;
    dirty[INTR] = RegisterWord::known(0);
    let mut forgotten = dirty;
    assert!(expire_write(
        &mut forgotten,
        real(WINDOW, FRAME_LIST) + 0x3C
    ));
    let stopped = WALKED | HCHALTED;
    assert_eq!(
        forgotten[STS],
        RegisterWord {
            value: !stopped,
            known: !stopped
        }
    );
    assert_eq!(
        forgotten[CMD],
        RegisterWord {
            value: !RUN_STOP,
            known: !RUN_STOP
        }
    );
    assert_eq!(recorded(&forgotten).count(), 0);
}

#[test]
fn a_walk_that_read_above_4_gib_records_the_high_half_of_its_start() {
    let words = record(BTreeSet::from([0x1_0000_0100, 0x1_0000_0104])).expect("the record lands");
    assert_eq!(ranges(&words), [(0x1_0000_0100, 8)]);
}

#[test]
fn a_write_to_a_recorded_byte_makes_run_stop_and_hchalted_unknown() {
    let (_, words) = enabled();
    assert_eq!(words[CMD].known & RUN_STOP, RUN_STOP);
    assert_eq!(words[STS].known & HCHALTED, HCHALTED);
    let mut forgotten = words;
    expire_write(&mut forgotten, real(WINDOW, QHS + 0x18));
    assert_eq!(forgotten[CMD].known & RUN_STOP, 0);
    assert_eq!(forgotten[CMD].known | RUN_STOP, words[CMD].known);
    assert_eq!(forgotten[STS].known & HCHALTED, 0);
}

#[test]
fn the_periodic_enable_keeps_the_ranges_that_the_start_recorded() {
    let mut mem = frame_list(LINK_TERMINATE);
    mem.apply_dma_window_change(DmaWindowChange::Map(ASYNC_WINDOW))
        .unwrap();
    let list = ASYNC_WINDOW.bus_address as u32;
    put(&mut mem, ASYNC_WINDOW, list, list | 2);
    put(&mut mem, ASYNC_WINDOW, list + 4, 0x8000);
    put(&mut mem, ASYNC_WINDOW, list + 0x18, HALTED_TOKEN);
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    words[CMD] = RegisterWord {
        value: USBCMD_RESET_VALUE,
        known: !USBCMD_PARK_BITS,
    };
    words[STS] = RegisterWord::known(USBSTS_RESET_VALUE);
    words[INTR] = RegisterWord::known(USBINTR_RESET_VALUE);
    words[ASYNC] = RegisterWord::known(list);
    words[PERIODIC] = RegisterWord {
        value: FRAME_LIST,
        known: !PERIODICLISTBASE_RESERVED_BITS,
    };
    let start = RegisterStore {
        value: KERNEL_START,
        own: u32::MAX,
    };
    assert!(apply_store(
        "4.93",
        &[],
        &[],
        &mut words,
        CMD,
        start,
        test_memory(&mem)
    ));
    let words = enable(words, &mem, KERNEL_ENABLE).expect("the enable lands");
    let start_ranges = queue_head_ranges(ASYNC_WINDOW, list);
    assert!(ranges(&words).ends_with(&start_ranges));
    let mut after = words;
    expire_write(&mut after, start_ranges[1].0);
    assert_eq!(recorded(&after).count(), 0);
}

#[test]
fn a_halt_empties_the_walk_record_so_later_writes_keep_the_walked_sources() {
    let (mem, words) = enabled();
    let store = RegisterStore {
        value: (KERNEL_ENABLE | 0x10) & !1,
        own: !START_UNKNOWN,
    };
    let mut halted = words;
    assert!(apply_store(
        "4.93",
        &[],
        &[],
        &mut halted,
        CMD,
        store,
        test_memory(&mem)
    ));
    assert_eq!(recorded(&halted).count(), 0);
    let mut after = halted;
    assert!(expire_write(&mut after, real(WINDOW, FRAME_LIST) + 0x3C));
    assert_eq!(after, halted);
    assert_eq!(after[STS].known & WALKED, WALKED);
}

/// The record after a walk that read the word at each address of `read`,
/// or `None` when the record refuses the walk.
fn record(read: BTreeSet<u64>) -> Option<[RegisterWord; WORDS]> {
    record_more(running_words(), read)
}

/// The record of `words` after a walk that read the word at each address
/// of `read`, or `None` when the record refuses the walk.
fn record_more(
    mut words: [RegisterWord; WORDS],
    read: BTreeSet<u64>,
) -> Option<[RegisterWord; WORDS]> {
    let mem = GuestMemory::new(0);
    let read = RefCell::new(read);
    let memory = ControllerMemory {
        dma: mem.dma_view(),
        bus: 1,
        device: 1,
        read: &read,
    };
    record_walk(&mut words, memory).then_some(words)
}

#[test]
fn the_record_joins_the_words_that_touch_or_overlap() {
    let words = record(BTreeSet::from([0x100, 0x104, 0x10C, 0x10E])).expect("the record lands");
    assert_eq!(ranges(&words), [(0x100, 8), (0x10C, 6)]);
}

#[test]
fn a_later_walk_inside_a_recorded_range_keeps_the_whole_range() {
    let first = record(BTreeSet::from([0x100, 0x104, 0x108, 0x10C])).expect("the record lands");
    assert_eq!(ranges(&first), [(0x100, 16)]);
    let words = record_more(first, BTreeSet::from([0x104])).expect("the record lands");
    assert_eq!(ranges(&words), [(0x100, 16)]);
}

#[test]
fn a_walk_of_more_ranges_than_the_record_holds_is_refused() {
    let separate = |count: usize| (0..count as u64).map(|i| i * 8).collect::<BTreeSet<_>>();
    let full = record(separate(RECORD_SLOTS)).expect("the record lands");
    assert_eq!(recorded(&full).count(), RECORD_SLOTS);
    assert!(record(separate(RECORD_SLOTS + 1)).is_none());
}

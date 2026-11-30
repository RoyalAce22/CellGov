//! The walk record: the known 0s of the interrupt sources that the walks
//! of the schedules support hold only while each recorded DMA window
//! keeps its generation.

use cellgov_mem::{
    ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, RegisterStore, RegisterWord,
};
use cellgov_ps3_abi::hw::ehci::{
    LINK_TERMINATE, PERIODICLISTBASE_RESERVED_BITS, USBCMD_PARK_BITS, USBCMD_RESET_VALUE,
    USBINTR_RESET_VALUE, USBSTS_RESET_VALUE,
};

use super::periodic_enable_rule_tests::{
    enable, frame_list, put, queue_head, running_words, FRAME_LIST, HALTED_TOKEN, KERNEL_ENABLE,
    QHS, START_UNKNOWN, WINDOW,
};
use super::{apply_store, recorded, test_memory, ASYNC, CMD, INTR, PERIODIC, STS, WORDS};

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

/// [EHCI p:22 s:2.3.2] Bit 2 of USBSTS is Port Change Detect, which no walk supports.
const PORT_CHANGE_DETECT: u32 = 0x04;

/// [EHCI p:21 s:2.3.2] USBINT, USBERRINT and Host System Error: bits 0, 1 and 4 of USBSTS.
const WALKED: u32 = 0x13;

/// [OFW-4.93 lv2_kernel a:0x8000000000245EBC-0x8000000000245EC8] The kernel's start store: lis r0,0x2; ori r0,r0,0xb29; stw r0,0(r10).
const KERNEL_START: u32 = 0x0002_0B29;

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

fn write(mem: &mut GuestMemory, real: u64) {
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    mem.apply_commit(range, &[0; 4]).unwrap();
}

/// The generation of [`WINDOW`] in `mem`.
fn generations(mem: &GuestMemory) -> Vec<u64> {
    let view = mem.dma_view();
    vec![view.window_generation(1, 1, WINDOW.bus_address).unwrap().1]
}

/// A window of the controller at bus address 0xD000_0000 + `i` * 64K
/// over the real memory of [`WINDOW`].
fn alias(i: u32) -> DmaWindow {
    DmaWindow {
        bus_address: 0xD000_0000 + u64::from(i) * 0x1_0000,
        ..WINDOW
    }
}

#[test]
fn the_periodic_enable_records_the_generation_of_each_window_that_the_walk_read() {
    let mut mem = frame_list(LINK_TERMINATE);
    mem.apply_dma_window_change(DmaWindowChange::Map(alias(1)))
        .unwrap();
    let words = enable(running_words(), &mem, KERNEL_ENABLE).expect("the enable lands");
    assert_eq!(recorded(&words).collect::<Vec<_>>(), generations(&mem));
}

#[test]
fn the_start_of_the_asynchronous_schedule_records_the_generation_of_each_window() {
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
    assert_eq!(recorded(&words).collect::<Vec<_>>(), generations(&mem));
}

#[test]
fn the_interrupt_enable_lands_after_a_write_beside_each_recorded_window() {
    let (mut mem, words) = enabled();
    write(&mut mem, WINDOW.real + WINDOW.length);
    let after = interrupts(words, &mem, KERNEL_INTERRUPTS).expect("the store lands");
    assert_eq!(after[STS], words[STS]);
}

#[test]
fn a_write_into_a_recorded_window_makes_the_walked_sources_unknown() {
    let (mut mem, words) = enabled();
    assert_eq!(words[STS].known & WALKED, WALKED);
    write(&mut mem, WINDOW.real + 0x3C);
    assert_eq!(interrupts(words, &mem, KERNEL_INTERRUPTS), None);
    let disabled = interrupts(words, &mem, 0).expect("the store lands");
    assert_eq!(disabled[STS].known & WALKED, 0);
    assert_eq!(disabled[STS].known | WALKED | HCHALTED, words[STS].known);
    assert_eq!(recorded(&disabled).count(), 0);
}

#[test]
fn a_write_into_a_recorded_window_makes_run_stop_and_hchalted_unknown() {
    let (mut mem, words) = enabled();
    assert_eq!(words[CMD].known & RUN_STOP, RUN_STOP);
    assert_eq!(words[STS].known & HCHALTED, HCHALTED);
    write(&mut mem, WINDOW.real + 0x3C);
    assert_eq!(interrupts(words, &mem, PORT_CHANGE_DETECT), None);
    let disabled = interrupts(words, &mem, 0).expect("the store lands");
    assert_eq!(disabled[CMD].known & RUN_STOP, 0);
    assert_eq!(disabled[CMD].known | RUN_STOP, words[CMD].known);
    assert_eq!(disabled[STS].known & HCHALTED, 0);
}

#[test]
fn the_periodic_enable_keeps_the_windows_that_the_start_recorded() {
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
    assert_eq!(recorded(&words).count(), 2);
    write(&mut mem, ASYNC_WINDOW.real + 0x18);
    assert_eq!(interrupts(words, &mem, KERNEL_INTERRUPTS), None);
}

#[test]
fn a_change_to_the_windows_of_the_controller_refuses_the_enable_of_a_walked_source() {
    type Change = fn(&mut GuestMemory);
    let cases: [(&str, Change); 3] = [
        ("close", |m| {
            m.apply_dma_window_change(DmaWindowChange::Close { bus: 1, device: 1 })
                .unwrap()
        }),
        ("unmap", |m| {
            m.apply_dma_window_change(DmaWindowChange::Unmap {
                bus: 1,
                device: 1,
                bus_address: WINDOW.bus_address,
            })
            .unwrap()
        }),
        ("map of another window", |m| {
            m.apply_dma_window_change(DmaWindowChange::Map(DmaWindow {
                bus_address: 0xD000_0000,
                ..WINDOW
            }))
            .unwrap()
        }),
    ];
    assert_eq!(cases.len(), 3);
    for (what, change) in cases {
        let (mut mem, words) = enabled();
        change(&mut mem);
        assert_eq!(interrupts(words, &mem, 0x01), None, "{what}");
    }
}

#[test]
fn a_halt_empties_the_walk_record_so_later_writes_keep_the_walked_sources() {
    let (mut mem, words) = enabled();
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
    write(&mut mem, WINDOW.real + 0x3C);
    let after = interrupts(halted, &mem, 0).expect("the store lands");
    assert_eq!(after[STS].known & WALKED, WALKED);
}

#[test]
fn a_walk_through_more_windows_than_the_record_holds_is_refused() {
    for (extra, lands) in [(3u32, true), (4, false)] {
        let mut mem = frame_list(LINK_TERMINATE);
        // Entry i reaches the first queue head through window i.
        for i in 1..=extra {
            mem.apply_dma_window_change(DmaWindowChange::Map(alias(i)))
                .unwrap();
            let link = (alias(i).bus_address as u32 + (QHS - WINDOW.bus_address as u32)) | 2;
            put(&mut mem, WINDOW, FRAME_LIST + i * 4, link);
        }
        let words = enable(running_words(), &mem, KERNEL_ENABLE);
        assert_eq!(words.is_some(), lands, "{extra} more windows");
    }
}

//! The periodic schedule enable of a running controller: the kernel's
//! write-back of USBCMD lands only when each entry of the frame list that
//! USBCMD selects reaches only idle elements.

use cellgov_mem::{
    ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, PageSize, Region, RegisterStore,
    RegisterWord,
};
use cellgov_ps3_abi::hw::ehci::{LINK_TERMINATE, PERIODICLISTBASE_RESERVED_BITS};

use super::{apply_store, test_memory, ASYNC, CMD, PERIODIC, STS, WORDS};

/// The USBCMD word after the kernel's start: the start store 0x00020B29
/// with the park bits unknown, which load as 0. Frame List Size holds 10b
/// [OFW-4.93 lv2_kernel a:0x8000000000245EBC-0x8000000000245EC8].
const RUNNING_CMD: u32 = 0x0002_0029;

/// The unknown bits of USBCMD after the start: the park bits.
pub(super) const START_UNKNOWN: u32 = 0x0000_0B00;

/// [EHCI p:19 s:2.3.1] The Frame List Size field, bits 3:2 of USBCMD.
pub(super) const FLS: u32 = 0x0000_000C;

/// [OFW-4.93 lv2_kernel a:0x8000000000245ECC-0x8000000000245ED4] The kernel loads USBCMD, sets bit 4 with ori and stores the word back.
pub(super) const KERNEL_ENABLE: u32 = RUNNING_CMD | 0x10;

/// The window of the controller's schedule.
pub(super) const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x2000,
};

/// The first test queue head.
pub(super) const QHS: u32 = 0xC000_0000;

pub(super) const QH: u32 = 0x40;

/// The frame list, at the start of the window's second page.
pub(super) const FRAME_LIST: u32 = 0xC000_1000;

/// The last entry of the kernel's frame list.
pub(super) const LAST_ENTRY: u32 = FRAME_LIST + 255 * 4;

/// The number of entries that the kernel builds
/// [OFW-4.93 lv2_kernel a:0x8000000000245C5C-0x8000000000245EC8].
const KERNEL_ENTRIES: u32 = 256;

/// The overlay token that the kernel writes to each queue head: Halted = 1
/// and Active = 0 [OFW-4.93 lv2_kernel a:0x8000000000245C5C-0x8000000000245EC8].
pub(super) const HALTED_TOKEN: u32 = 0x40;

pub(super) fn put(mem: &mut GuestMemory, window: DmaWindow, bus_address: u32, value: u32) {
    let real = window.real + u64::from(bus_address) - window.bus_address;
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    mem.apply_commit(range, &value.to_be_bytes()).unwrap();
}

/// Writes a queue head at `at` with its horizontal `link`, its endpoint
/// characteristics and its overlay token.
pub(super) fn queue_head(
    mem: &mut GuestMemory,
    at: u32,
    link: u32,
    characteristics: u32,
    token: u32,
) {
    put(mem, WINDOW, at, link);
    put(mem, WINDOW, at + 4, characteristics);
    put(mem, WINDOW, at + 0x18, token);
}

/// A memory with [`WINDOW`] mapped and eight halted queue heads from
/// [`QHS`], each with a terminating link. The first [`KERNEL_ENTRIES`]
/// entries of the frame list reference them in turn, and each other entry
/// holds `tail`.
pub(super) fn frame_list(tail: u32) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    for i in 0..8 {
        queue_head(&mut mem, QHS + i * QH, LINK_TERMINATE, 0, HALTED_TOKEN);
    }
    for entry in 0..1024 {
        let link = if entry < KERNEL_ENTRIES {
            (QHS + (entry % 8) * QH) | 2
        } else {
            tail
        };
        put(&mut mem, WINDOW, FRAME_LIST + entry * 4, link);
    }
    mem
}

/// The registers after the kernel's start with the asynchronous schedule
/// enabled, with PERIODICLISTBASE at [`FRAME_LIST`].
pub(super) fn running_words() -> [RegisterWord; WORDS] {
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    words[CMD] = RegisterWord {
        value: RUNNING_CMD,
        known: !START_UNKNOWN,
    };
    words[STS] = RegisterWord {
        value: 0,
        known: !0x0000_A008,
    };
    words[ASYNC] = RegisterWord {
        value: 0,
        known: 0x1F,
    };
    words[PERIODIC] = RegisterWord {
        value: FRAME_LIST,
        known: !PERIODICLISTBASE_RESERVED_BITS,
    };
    words
}

/// The words after the kernel's write-back of `value` to USBCMD, with the
/// unknown bits of the start passed back, or `None` when the rule refuses
/// it.
pub(super) fn enable(
    mut words: [RegisterWord; WORDS],
    mem: &GuestMemory,
    value: u32,
) -> Option<[RegisterWord; WORDS]> {
    let store = RegisterStore {
        value,
        own: !START_UNKNOWN,
    };
    apply_store("4.93", &[], &[], &mut words, CMD, store, test_memory(mem)).then_some(words)
}

#[test]
fn the_kernels_enable_over_a_frame_list_of_idle_queue_heads_lands() {
    let words = enable(running_words(), &frame_list(LINK_TERMINATE), KERNEL_ENABLE)
        .expect("the enable lands");
    assert_eq!(
        words[CMD],
        RegisterWord {
            value: 0x0002_0039,
            known: !START_UNKNOWN,
        }
    );
    assert_eq!(
        words[STS],
        RegisterWord {
            value: 0,
            known: !0x0000_E008,
        }
    );
}

#[test]
fn an_entry_or_queue_head_the_controller_could_write_refuses_the_enable() {
    type Change = fn(&mut GuestMemory, &mut [RegisterWord; WORDS]);
    let cases: [(&str, Change); 7] = [
        ("fstn entry", |m, _| put(m, WINDOW, LAST_ENTRY, QHS | 6)),
        ("active", |m, _| {
            queue_head(m, QHS + 7 * QH, LINK_TERMINATE, 0, 0xC0)
        }),
        ("not halted", |m, _| {
            queue_head(m, QHS + 7 * QH, LINK_TERMINATE, 0, 0)
        }),
        ("nak count reload", |m, _| {
            queue_head(m, QHS + 7 * QH, LINK_TERMINATE, 0x1000_0000, HALTED_TOKEN)
        }),
        ("queue head outside the window", |m, _| {
            put(m, WINDOW, LAST_ENTRY, 0xD000_0000 | 2)
        }),
        ("entries outside the window", |m, _| {
            m.apply_dma_window_change(DmaWindowChange::Close { bus: 1, device: 1 })
                .unwrap();
            m.apply_dma_window_change(DmaWindowChange::Map(DmaWindow {
                length: 0x13FC,
                ..WINDOW
            }))
            .unwrap();
        }),
        ("base unknown", |_, w| {
            w[PERIODIC].known &= !0x1000;
        }),
    ];
    assert_eq!(cases.len(), 7);
    for (what, change) in cases {
        let (mut mem, mut words) = (frame_list(LINK_TERMINATE), running_words());
        change(&mut mem, &mut words);
        assert_eq!(enable(words, &mem, KERNEL_ENABLE), None, "{what}");
    }
}

#[test]
fn an_enable_outside_the_modelled_running_state_is_refused() {
    let mut enabled = running_words();
    enabled[CMD].value |= 0x10;
    let mut status_unknown = running_words();
    status_unknown[STS].known &= !0x4000;
    let mut status_set = running_words();
    status_set[STS].value |= 0x4000;
    let mut halted_unknown = running_words();
    halted_unknown[STS].known &= !0x1000;
    let mut halted = running_words();
    halted[CMD].value &= !1;
    halted[STS].value |= 0x1000;
    let mut written_unknown = running_words();
    written_unknown[CMD].known &= !0x40;
    let cases = [
        ("already enabled", enabled, KERNEL_ENABLE),
        ("status unknown", status_unknown, KERNEL_ENABLE),
        ("status set", status_set, KERNEL_ENABLE),
        ("halted unknown", halted_unknown, KERNEL_ENABLE),
        ("halted controller", halted, KERNEL_ENABLE),
        (
            "asynchronous schedule cleared",
            running_words(),
            KERNEL_ENABLE & !0x20,
        ),
        ("doorbell", running_words(), KERNEL_ENABLE | 0x40),
        ("written bit unknown", written_unknown, KERNEL_ENABLE),
    ];
    assert_eq!(cases.len(), 8);
    let mem = frame_list(LINK_TERMINATE);
    for (what, words, value) in cases {
        assert_eq!(enable(words, &mem, value), None, "{what}");
    }
}

#[test]
fn an_enable_that_passes_the_enable_bit_back_is_refused() {
    let mut words = running_words();
    let store = RegisterStore {
        value: KERNEL_ENABLE,
        own: !(START_UNKNOWN | 0x10),
    };
    let mem = frame_list(LINK_TERMINATE);
    assert!(!apply_store(
        "4.93",
        &[],
        &[],
        &mut words,
        CMD,
        store,
        test_memory(&mem)
    ));
}

#[test]
fn a_periodic_queue_head_that_links_to_itself_ends_its_walk() {
    let mut mem = frame_list(LINK_TERMINATE);
    queue_head(&mut mem, QHS, QHS | 2, 0, HALTED_TOKEN);
    assert!(enable(running_words(), &mem, KERNEL_ENABLE).is_some());
}

/// The window of the walk limit test: a frame list at its start and
/// 64-byte queue heads after it, so no queue head crosses a 4K page.
const WIDE: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x22000,
};

/// A memory where entry `i` of the frame list reaches queue heads `2i`
/// and `2i + 1`, and entry 0 also reaches `2048` when `extra` holds.
fn wide_list(extra: bool) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x30000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WIDE))
        .unwrap();
    let qh = |n: u32| 0xC000_1000 + n * 0x40;
    let head = |mem: &mut GuestMemory, n: u32, link: u32| {
        put(mem, WIDE, qh(n), link);
        put(mem, WIDE, qh(n) + 0x18, HALTED_TOKEN);
    };
    for entry in 0..1024 {
        put(&mut mem, WIDE, 0xC000_0000 + entry * 4, qh(2 * entry) | 2);
        head(&mut mem, 2 * entry, qh(2 * entry + 1) | 2);
        head(&mut mem, 2 * entry + 1, LINK_TERMINATE);
    }
    if extra {
        head(&mut mem, 1, qh(2048) | 2);
        head(&mut mem, 2048, LINK_TERMINATE);
    }
    mem
}

#[test]
fn a_frame_list_that_reaches_more_queue_heads_than_the_walk_reads_refuses_the_enable() {
    let mut words = running_words();
    words[PERIODIC].value = 0xC000_0000;
    words[CMD].value &= !FLS;
    let enable_1024 = KERNEL_ENABLE & !FLS;
    assert!(enable(words, &wide_list(false), enable_1024).is_some());
    assert_eq!(enable(words, &wide_list(true), enable_1024), None);
}

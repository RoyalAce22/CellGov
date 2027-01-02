//! The start of the controller: a store that sets Run/Stop lands only
//! when the asynchronous schedule it enables holds idle queue heads.

use cellgov_mem::{
    ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, PageSize, Region, RegisterStore,
    RegisterWord,
};
use cellgov_ps3_abi::hw::ehci::{
    LINK_TERMINATE, PERIODICLISTBASE_RESERVED_BITS, USBCMD_PARK_BITS, USBCMD_RESET_VALUE,
    USBINTR_RESET_VALUE, USBSTS_RESET_VALUE,
};

use super::{apply_store, test_memory, ASYNC, CMD, INTR, PERIODIC, STS, WORDS};

/// [OFW-4.93 lv2_kernel a:0x8000000000245EBC-0x8000000000245EC8] The kernel's start store: lis r0,0x2; ori r0,r0,0xb29; stw r0,0(r10).
const KERNEL_START: u32 = 0x0002_0B29;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x2000,
};

const LIST: u32 = 0xC000_0000;

const QH: u32 = 0x40;

/// The overlay token that the kernel writes to each queue head: Halted = 1
/// and Active = 0 [OFW-4.93 lv2_kernel a:0x8000000000245C5C-0x8000000000245EC8].
const HALTED_TOKEN: u32 = 0x40;

fn put(mem: &mut GuestMemory, bus_address: u32, value: u32) {
    let real = WINDOW.real + u64::from(bus_address) - WINDOW.bus_address;
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    mem.apply_commit(range, &value.to_be_bytes()).unwrap();
}

fn queue_head(mem: &mut GuestMemory, at: u32, link: u32, characteristics: u32, token: u32) {
    put(mem, at, link);
    put(mem, at + 4, characteristics);
    put(mem, at + 0x18, token);
}

/// A memory with the window mapped and a ring of `count` halted queue
/// heads from [`LIST`]; the first has H = 1.
fn ring(count: u32) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    for i in 0..count {
        let next = LIST + ((i + 1) % count) * QH;
        let head = if i == 0 { 0x8000 } else { 0 };
        queue_head(&mut mem, LIST + i * QH, next | 2, head, HALTED_TOKEN);
    }
    mem
}

/// The registers after the kernel's reset and its ASYNCLISTADDR and
/// PERIODICLISTBASE stores.
fn reset_words() -> [RegisterWord; WORDS] {
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    words[CMD] = RegisterWord {
        value: USBCMD_RESET_VALUE,
        known: !USBCMD_PARK_BITS,
    };
    words[STS] = RegisterWord::known(USBSTS_RESET_VALUE);
    words[INTR] = RegisterWord::known(USBINTR_RESET_VALUE);
    words[ASYNC] = RegisterWord::known(LIST);
    words[PERIODIC] = RegisterWord {
        value: 0xC000_1000,
        known: !PERIODICLISTBASE_RESERVED_BITS,
    };
    words
}

/// The words after the code's own store of `value` to USBCMD, or `None`
/// when the rule refuses it.
fn start(
    mut words: [RegisterWord; WORDS],
    mem: &GuestMemory,
    value: u32,
) -> Option<[RegisterWord; WORDS]> {
    let store = RegisterStore {
        value,
        own: u32::MAX,
    };
    apply_store("4.93", &[], &[], &mut words, CMD, store, test_memory(mem)).then_some(words)
}

#[test]
fn the_kernels_start_over_a_ring_of_halted_queue_heads_runs_the_controller() {
    let words = start(reset_words(), &ring(4), KERNEL_START).expect("the start lands");
    assert_eq!(
        words[CMD],
        RegisterWord {
            value: 0x0002_0029,
            known: !0x0000_0B00,
        }
    );
    assert_eq!(
        words[STS],
        RegisterWord {
            value: 0,
            known: !0x0000_A008,
        }
    );
    assert_eq!(
        words[ASYNC],
        RegisterWord {
            value: 0,
            known: 0x1F,
        }
    );
}

#[test]
fn a_start_with_no_schedule_enabled_reads_no_memory() {
    let mem = GuestMemory::new(0);
    let words = start(reset_words(), &mem, 0x0008_0001).expect("the start lands");
    assert_eq!(words[CMD].value, 0x0008_0001);
    assert_eq!(
        words[STS],
        RegisterWord {
            value: 0,
            known: !0x0000_0008,
        }
    );
    // A store that keeps a schedule enable bit needs no status of that
    // schedule.
    let mut words = reset_words();
    words[STS].known &= !0xC000;
    let words = start(words, &mem, 0x0008_0001).expect("a kept enable bit needs no status");
    assert_eq!(
        words[STS],
        RegisterWord {
            value: 0,
            known: !0x0000_C008,
        }
    );
}

#[test]
fn a_queue_head_the_controller_could_write_or_an_unreadable_one_refuses_the_start() {
    type Change = fn(&mut GuestMemory, &mut [RegisterWord; WORDS]);
    let cases: [(&str, Change); 7] = [
        ("active", |m, _| {
            queue_head(m, LIST + QH, (LIST + 2 * QH) | 2, 0, 0xC0)
        }),
        ("not halted", |m, _| {
            queue_head(m, LIST + QH, (LIST + 2 * QH) | 2, 0, 0)
        }),
        ("nak count reload", |m, _| {
            queue_head(m, LIST + QH, (LIST + 2 * QH) | 2, 0x1000_0000, HALTED_TOKEN)
        }),
        ("itd link", |m, _| {
            queue_head(m, LIST + QH, LIST + 2 * QH, 0, HALTED_TOKEN)
        }),
        ("outside the window", |m, _| {
            queue_head(m, LIST + QH, 0xD000_0000 | 2, 0, HALTED_TOKEN)
        }),
        ("unmapped", |m, _| {
            m.apply_dma_window_change(DmaWindowChange::Close { bus: 1, device: 1 })
                .unwrap()
        }),
        ("list address unknown", |_, w| {
            w[ASYNC] = RegisterWord {
                value: LIST,
                known: !1,
            }
        }),
    ];
    assert_eq!(cases.len(), 7);
    for (what, change) in cases {
        let (mut mem, mut words) = (ring(4), reset_words());
        change(&mut mem, &mut words);
        assert_eq!(start(words, &mem, KERNEL_START), None, "{what}");
    }
}

#[test]
fn a_list_of_more_queue_heads_than_the_walk_reads_refuses_the_start() {
    assert!(start(reset_words(), &ring(64), KERNEL_START).is_some());
    assert_eq!(start(reset_words(), &ring(65), KERNEL_START), None);
}

#[test]
fn a_start_store_outside_the_modelled_start_is_refused() {
    type Change = fn(&mut [RegisterWord; WORDS]);
    let cases: [(&str, Change, u32); 14] = [
        (
            "asynchronous disable with an unknown status",
            start_and_stop,
            KERNEL_START & !0x20,
        ),
        (
            "asynchronous enable with an unknown enable bit",
            |w| w[CMD].known &= !0x20,
            KERNEL_START,
        ),
        (
            "asynchronous enable with a status of 1",
            |w| w[STS].value |= 0x8000,
            KERNEL_START,
        ),
        (
            "asynchronous enable with an unknown status",
            |w| w[STS].known &= !0x8000,
            KERNEL_START,
        ),
        (
            "periodic disable with an unknown status",
            |w| {
                w[CMD].value |= 0x10;
                w[STS].known &= !0x4000;
            },
            KERNEL_START,
        ),
        ("periodic schedule", |_| (), KERNEL_START | 0x10),
        (
            "already running",
            |w| w[CMD] = RegisterWord::known(0x0008_0001),
            KERNEL_START,
        ),
        ("run stop unknown", |w| w[CMD].known &= !0x1, KERNEL_START),
        ("halted unknown", |w| w[STS].known &= !0x1000, KERNEL_START),
        (
            "invalid threshold",
            |_| (),
            (KERNEL_START & !0x00FF_0000) | 0x0003_0000,
        ),
        ("park count 0", |_| (), KERNEL_START & !0x300),
        ("reset with start", |_| (), KERNEL_START | 0x2),
        ("doorbell", |_| (), KERNEL_START | 0x40),
        ("reserved frame list size", |_| (), KERNEL_START | 0xC),
    ];
    let mem = ring(4);
    for (what, change, value) in cases {
        let mut words = reset_words();
        change(&mut words);
        assert_eq!(start(words, &mem, value), None, "{what}");
    }
}

/// Starts the controller with the asynchronous schedule enabled, then
/// stops it with a store that passes back the unknown park bits.
fn start_and_stop(words: &mut [RegisterWord; WORDS]) {
    let mem = ring(4);
    *words = start(*words, &mem, KERNEL_START).expect("the start lands");
    let stop = RegisterStore {
        value: KERNEL_START & !0xB01,
        own: !0xB00,
    };
    let memory = test_memory(&mem);
    assert!(apply_store("4.93", &[], &[], words, CMD, stop, memory));
}

#[test]
fn a_start_with_a_passed_back_bit_is_refused() {
    let mut words = reset_words();
    let store = RegisterStore {
        value: KERNEL_START,
        own: !0x0000_0100,
    };
    let mem = ring(4);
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
fn a_terminate_bit_in_an_asynchronous_link_does_not_end_the_walk() {
    let mut mem = ring(4);
    queue_head(
        &mut mem,
        LIST,
        (LIST + QH) | LINK_TERMINATE | 2,
        0x8000,
        HALTED_TOKEN,
    );
    assert!(start(reset_words(), &mem, KERNEL_START).is_some());
    queue_head(&mut mem, LIST + 2 * QH, (LIST + 3 * QH) | 2, 0, 0x80);
    assert_eq!(start(reset_words(), &mem, KERNEL_START), None);
}

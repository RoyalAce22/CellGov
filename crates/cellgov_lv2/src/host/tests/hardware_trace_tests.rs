//! Semaphore, event flag and process answers held against the reference
//! console.
//!
//! Each test drives the dispatcher with the arguments of one committed
//! probe and compares CellGov's answers with the probe's capture:
//!
//! - `tests/micro/lv2/lv2_semaphore_refusals_wakes`: create count ranges,
//!   calls on dead ids, count bookkeeping and the waiters a post wakes;
//! - `tests/micro/lv2/lv2_event_flag_answers`: refusals, output words
//!   and the set, clear and get arithmetic;
//! - `tests/micro/lv2/lv2_event_flag_wake_order`: which set wakes a
//!   waiter, which waiter a set wakes on a FIFO flag, what a clearing
//!   wake keeps, what a cancel reports, and which of two trywaits takes
//!   one bit;
//! - `tests/micro/lv2/lv2_process_object_counts`: the object counts and
//!   the PARAM.SFO buffer;
//! - `tests/micro/lv2/lv2_paramsfo_fields`: the PARAM.SFO buffer for a
//!   title that sets the fields other than `TITLE_ID`.
//!
//! A probe's layout header names every payload word a test reads. A test
//! returns early when its probe has no capture under the reference
//! profile. A probe's preset in an output word means that the console
//! left the word alone, so CellGov must emit no store there.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};

use crate::dispatch::{Lv2Dispatch, PendingResponse};
use crate::host::test_support::{
    console_payload, extract_write_u32, payload_u32, seed_primary_ppu, valid_sync_attr_bytes,
    FakeRuntime, SYNC_ATTR_SIZE, VALID_SYNC_ATTR_PTR,
};
use crate::host::Lv2Host;
use crate::ppu_thread::PpuThreadAttrs;
use crate::request::Lv2Request;

/// A 32-byte window the fake runtime leaves zeroed: an all-zero
/// attribute block.
const ZEROED_SYNC_ATTR_PTR: u32 = 0x900;

/// The event flag probes' `attr_prio` and `attr_fifo` blocks: the
/// named protocol, process-private, and any number of waiters. The
/// semaphore probes and the process probe use the FIFO, multiple-waiter
/// block at `VALID_SYNC_ATTR_PTR`.
const FLAG_ATTR_PRIO_PTR: u32 = 0xA00;
const FLAG_ATTR_FIFO_PTR: u32 = 0xA40;

/// An id no create returned: the event flag probe's `BAD_ID`.
const BAD_ID: u32 = 0x1234_5678;

const ID_PTR: u32 = 0x100;
const OUT_PTR: u32 = 0x200;

fn code_of(d: &Lv2Dispatch) -> u32 {
    match d {
        Lv2Dispatch::Immediate { code, .. } => *code as u32,
        other => panic!("expected Immediate, got {other:?}"),
    }
}

fn immediate_effects(d: &Lv2Dispatch) -> &[Effect] {
    match d {
        Lv2Dispatch::Immediate { effects, .. } => effects,
        other => panic!("expected Immediate, got {other:?}"),
    }
}

/// The big-endian u64 a `SharedWriteIntent` stores.
fn extract_write_u64(effect: &Effect) -> u64 {
    match effect {
        Effect::SharedWriteIntent { bytes, .. } => {
            let b = bytes.bytes();
            assert_eq!(b.len(), 8);
            u64::from_be_bytes(b.try_into().expect("8 bytes"))
        }
        other => panic!("expected SharedWriteIntent, got {other:?}"),
    }
}

fn spawn_thread(host: &mut Lv2Host, unit: UnitId) {
    host.ppu_threads_mut()
        .create(
            unit,
            PpuThreadAttrs {
                entry: 0,
                arg: 0,
                stack_base: 0,
                stack_size: 0,
                priority: 0,
                tls_base: 0,
            },
        )
        .unwrap();
}

/// A process-private event flag attribute block of `protocol` with
/// the multiple-waiter type.
fn flag_attr_bytes(protocol: u32) -> [u8; SYNC_ATTR_SIZE] {
    use cellgov_ps3_abi::lv2::sync::{
        event_flag_attribute as layout, SYS_SYNC_NOT_PROCESS_SHARED, SYS_SYNC_WAITER_MULTIPLE,
    };
    let mut attr = [0u8; SYNC_ATTR_SIZE];
    for (at, word) in [
        (layout::PROTOCOL_OFFSET, protocol),
        (layout::PSHARED_OFFSET, SYS_SYNC_NOT_PROCESS_SHARED),
        (layout::TYPE_OFFSET, SYS_SYNC_WAITER_MULTIPLE),
    ] {
        attr[at..at + 4].copy_from_slice(&word.to_be_bytes());
    }
    attr
}

fn fresh_host() -> (Lv2Host, FakeRuntime, UnitId) {
    use cellgov_ps3_abi::lv2::sync::{SYS_SYNC_FIFO, SYS_SYNC_PRIORITY};
    let mut mem = GuestMemory::new(0x10000);
    for (at, block) in [
        (VALID_SYNC_ATTR_PTR, valid_sync_attr_bytes()),
        (FLAG_ATTR_PRIO_PTR, flag_attr_bytes(SYS_SYNC_PRIORITY)),
        (FLAG_ATTR_FIFO_PTR, flag_attr_bytes(SYS_SYNC_FIFO)),
    ] {
        let range = ByteRange::new(GuestAddr::new(u64::from(at)), block.len() as u64)
            .expect("the block fits the address space");
        mem.apply_commit(range, &block)
            .expect("the block lies in the fake runtime's memory");
    }
    let mut host = Lv2Host::new();
    let rt = FakeRuntime::with_memory(mem);
    let src = UnitId::new(0);
    seed_primary_ppu(&mut host, src);
    (host, rt, src)
}

// ---------------------------------------------------------------
// lv2_semaphore_refusals_wakes: u32 payload words, from its
// `ppu/layout.h`
// ---------------------------------------------------------------

const SEM_PROBE: &str = "lv2_semaphore_refusals_wakes";

/// The preset of the create's id word and the get_value word.
const SEMW_PRESET: u32 = 0xA5A5_A5A5;

const R_HDR_WORDS: usize = 4;
const R_CREATE_STRIDE: usize = 3;
const R_STALE_SETUP_WORDS: usize = 2;
const R_DEAD_WORDS: usize = 9;
const R_ZERO_BASE: usize = R_HDR_WORDS + 5 * R_CREATE_STRIDE + R_STALE_SETUP_WORDS;
const R_STALE_BASE: usize = R_ZERO_BASE + R_DEAD_WORDS;
const R_CNT_BASE: usize = R_STALE_BASE + R_DEAD_WORDS;
const R_A_BASE: usize = R_CNT_BASE + 10;
const R_B_BASE: usize = R_A_BASE + 41;
const R_C_BASE: usize = R_B_BASE + 13;
const R_D_BASE: usize = R_C_BASE + 17;

fn sem_words() -> Option<Vec<u32>> {
    let payload = console_payload(SEM_PROBE)?;
    Some(
        (0..payload.len() / 4)
            .map(|i| payload_u32(&payload, 4 * i))
            .collect(),
    )
}

fn create_semaphore(
    host: &mut Lv2Host,
    rt: &FakeRuntime,
    src: UnitId,
    initial: i32,
    max: i32,
) -> u32 {
    let created = host.dispatch(
        Lv2Request::SemaphoreCreate {
            id_ptr: ID_PTR,
            attr_ptr: VALID_SYNC_ATTR_PTR,
            initial,
            max,
        },
        src,
        rt,
    );
    match &created {
        Lv2Dispatch::Immediate {
            code: 0,
            effects: e,
        } => extract_write_u32(&e[0]),
        other => panic!("expected Immediate(0), got {other:?}"),
    }
}

fn semaphore_value(host: &mut Lv2Host, rt: &FakeRuntime, src: UnitId, id: u32) -> u32 {
    let r = host.dispatch(
        Lv2Request::SemaphoreGetValue {
            id,
            out_ptr: OUT_PTR,
        },
        src,
        rt,
    );
    match &r {
        Lv2Dispatch::Immediate {
            code: 0,
            effects: e,
        } => extract_write_u32(&e[0]),
        other => panic!("expected Immediate(0), got {other:?}"),
    }
}

#[test]
fn semaphore_create_refuses_the_count_ranges_the_console_refuses() {
    let Some(words) = sem_words() else {
        return;
    };
    // (case, initial, max), from the probe's `count_cases`. Case 3, a
    // negative initial count under a positive maximum, is left out: the
    // console accepts it and CellGov refuses it, and the microtest case
    // holds that divergence.
    for (k, initial, max) in [(0, 2, 2), (1, 3, 2), (2, 0, 0), (4, 0, -1)] {
        let (mut host, rt, src) = fresh_host();
        let r = host.dispatch(
            Lv2Request::SemaphoreCreate {
                id_ptr: ID_PTR,
                attr_ptr: VALID_SYNC_ATTR_PTR,
                initial,
                max,
            },
            src,
            &rt,
        );
        let at = R_HDR_WORDS + R_CREATE_STRIDE * k;
        assert_eq!(code_of(&r), words[at], "create({initial}, {max})");
        assert_eq!(
            u32::from(!immediate_effects(&r).is_empty()),
            words[at + 1],
            "create({initial}, {max}) id word written"
        );
    }
}

#[test]
fn semaphore_calls_on_id_0_and_a_destroyed_id_answer_as_on_the_console() {
    let Some(words) = sem_words() else {
        return;
    };
    let (mut host, rt, src) = fresh_host();
    let stale = create_semaphore(&mut host, &rt, src, 1, 4);
    assert_eq!(
        code_of(&host.dispatch(Lv2Request::SemaphoreDestroy { id: stale }, src, &rt)),
        0
    );
    for (id, base) in [(0, R_ZERO_BASE), (stale, R_STALE_BASE)] {
        let calls = [
            Lv2Request::SemaphorePost { id, val: 1 },
            Lv2Request::SemaphorePost { id, val: 0 },
            Lv2Request::SemaphorePost { id, val: -1 },
            Lv2Request::SemaphoreWait { id, timeout: 1_000 },
            Lv2Request::SemaphoreWait { id, timeout: 0 },
            Lv2Request::SemaphoreGetValue {
                id,
                out_ptr: OUT_PTR,
            },
        ];
        for (i, request) in calls.into_iter().enumerate() {
            let r = host.dispatch(request, src, &rt);
            assert_eq!(code_of(&r), words[base + i], "{request:?}");
            if i == 5 {
                assert_eq!(
                    words[base + 6],
                    SEMW_PRESET,
                    "get_value word on the console"
                );
                assert!(immediate_effects(&r).is_empty(), "get_value stores nothing");
            }
        }
        let trywait = host.dispatch(Lv2Request::SemaphoreTryWait { id }, src, &rt);
        assert_eq!(code_of(&trywait), words[base + 7], "trywait on {id:#x}");
        let destroy = host.dispatch(Lv2Request::SemaphoreDestroy { id }, src, &rt);
        assert_eq!(code_of(&destroy), words[base + 8], "destroy of {id:#x}");
    }
}

#[test]
fn semaphore_wait_and_trywait_each_take_one_from_the_count() {
    let Some(words) = sem_words() else {
        return;
    };
    let (mut host, rt, src) = fresh_host();
    let id = create_semaphore(&mut host, &rt, src, 2, 2);
    assert_eq!(
        semaphore_value(&mut host, &rt, src, id),
        words[R_CNT_BASE + 2]
    );
    let wait = host.dispatch(Lv2Request::SemaphoreWait { id, timeout: 0 }, src, &rt);
    assert_eq!(code_of(&wait), words[R_CNT_BASE + 3]);
    assert_eq!(
        semaphore_value(&mut host, &rt, src, id),
        words[R_CNT_BASE + 5]
    );
    let trywait = host.dispatch(Lv2Request::SemaphoreTryWait { id }, src, &rt);
    assert_eq!(code_of(&trywait), words[R_CNT_BASE + 6]);
    assert_eq!(
        semaphore_value(&mut host, &rt, src, id),
        words[R_CNT_BASE + 8]
    );
}

/// One post of a wake class: its count, and the payload words of its
/// answer, of each waiter's "has returned" flag and of the count read
/// after it.
struct SemPost {
    val: i32,
    rc: usize,
    flags: &'static [usize],
    value: usize,
}

/// One wake class: the semaphore's counts, the waiters' timeouts in
/// park order, and its posts in order.
struct SemWakeClass {
    class: u32,
    initial: i32,
    max: i32,
    timeouts: &'static [u64],
    posts: &'static [SemPost],
}

const SEM_WAKE_CLASSES: [SemWakeClass; 4] = [
    SemWakeClass {
        class: 14,
        initial: 0,
        max: 4,
        timeouts: &[0, 20_000_000, 0],
        posts: &[
            SemPost {
                val: 1,
                rc: R_A_BASE + 13,
                flags: &[R_A_BASE + 14, R_A_BASE + 15, R_A_BASE + 16],
                value: R_A_BASE + 21,
            },
            SemPost {
                val: 2,
                rc: R_A_BASE + 25,
                flags: &[R_A_BASE + 26, R_A_BASE + 27, R_A_BASE + 28],
                value: R_A_BASE + 33,
            },
        ],
    },
    SemWakeClass {
        class: 16,
        initial: 0,
        max: 2,
        timeouts: &[0],
        posts: &[SemPost {
            val: 2,
            rc: R_B_BASE + 5,
            flags: &[R_B_BASE + 6],
            value: R_B_BASE + 9,
        }],
    },
    SemWakeClass {
        class: 17,
        initial: 0,
        max: 2,
        timeouts: &[0],
        posts: &[SemPost {
            val: 4,
            rc: R_C_BASE + 5,
            flags: &[R_C_BASE + 6],
            value: R_C_BASE + 9,
        }],
    },
    SemWakeClass {
        class: 18,
        initial: 0,
        max: 1,
        timeouts: &[0, 0],
        posts: &[SemPost {
            val: 2,
            rc: R_D_BASE + 9,
            flags: &[R_D_BASE + 10, R_D_BASE + 11],
            value: R_D_BASE + 15,
        }],
    },
];

#[test]
fn semaphore_post_wakes_and_counts_as_on_the_console() {
    // Class 14's two posts are classes 14 and 15 of the probe. A post
    // that would leave more than the maximum wakes nobody (class 17),
    // and a post past the maximum that the parked waiters take in full
    // wakes them all (class 18).
    let Some(words) = sem_words() else {
        return;
    };
    for c in &SEM_WAKE_CLASSES {
        let (mut host, rt, src) = fresh_host();
        let id = create_semaphore(&mut host, &rt, src, c.initial, c.max);
        let waiters: Vec<UnitId> = (1..=c.timeouts.len() as u64).map(UnitId::new).collect();
        for (&unit, &timeout) in waiters.iter().zip(c.timeouts) {
            spawn_thread(&mut host, unit);
            let parked = host.dispatch(Lv2Request::SemaphoreWait { id, timeout }, unit, &rt);
            assert!(
                matches!(parked, Lv2Dispatch::Block { .. }),
                "class {}: waiter must park, got {parked:?}",
                c.class
            );
        }
        let mut returned = vec![false; waiters.len()];
        for post in c.posts {
            let r = host.dispatch(Lv2Request::SemaphorePost { id, val: post.val }, src, &rt);
            let (code, woken) = match r {
                Lv2Dispatch::Immediate { code, .. } => (code as u32, Vec::new()),
                Lv2Dispatch::WakeAndReturn {
                    code,
                    woken_unit_ids,
                    ..
                } => (code as u32, woken_unit_ids),
                other => panic!("class {}: unexpected {other:?}", c.class),
            };
            assert_eq!(code, words[post.rc], "class {} post({})", c.class, post.val);
            for unit in woken {
                let i = waiters.iter().position(|&w| w == unit).expect("a waiter");
                returned[i] = true;
            }
            assert_eq!(post.flags.len(), waiters.len());
            for (i, &flag) in post.flags.iter().enumerate() {
                assert_eq!(
                    u32::from(returned[i]),
                    words[flag],
                    "class {} post({}) waiter {i}",
                    c.class,
                    post.val
                );
            }
            assert_eq!(
                semaphore_value(&mut host, &rt, src, id),
                words[post.value],
                "class {} post({}) count",
                c.class,
                post.val
            );
        }
    }
}

// ---------------------------------------------------------------
// lv2_event_flag_answers and lv2_event_flag_wake_order: u64 payload
// slots, from their `ppu/slots.h`
// ---------------------------------------------------------------

const FLAG_ANSWERS_PROBE: &str = "lv2_event_flag_answers";
const FLAG_WAKE_PROBE: &str = "lv2_event_flag_wake_order";

/// The preset of a 32-bit output word the kernel may write.
const CGEF_OUT_SENTINEL32: u64 = 0xA5A5_A5A5;

/// The flag value of the answers probe's flag A, and the subset of it
/// that classes 10 and 17 wait for.
const INIT_A: u64 = 0x8000_0001_0000_0001;
const SUBSET_A: u64 = 0x0000_0001_0000_0000;

const MODE_AND: u64 = 0x01;
const MODE_OR: u64 = 0x02;
const MODE_CLEAR_REQ: u64 = 0x10;

fn flag_slots(probe: &str) -> Option<Vec<u64>> {
    let payload = console_payload(probe)?;
    Some(
        payload
            .chunks_exact(8)
            .map(|s| u64::from_be_bytes(s.try_into().expect("8 bytes")))
            .collect(),
    )
}

/// The low word of a return-code slot: the probe stores r3
/// sign-extended.
fn rc(slots: &[u64], slot: usize) -> u32 {
    slots[slot] as u32
}

fn create_flag(host: &mut Lv2Host, rt: &FakeRuntime, src: UnitId, attr_ptr: u32, init: u64) -> u32 {
    let created = host.dispatch(
        Lv2Request::EventFlagCreate {
            id_ptr: ID_PTR,
            attr_ptr,
            init,
        },
        src,
        rt,
    );
    match &created {
        Lv2Dispatch::Immediate {
            code: 0,
            effects: e,
        } => extract_write_u32(&e[0]),
        other => panic!("expected Immediate(0), got {other:?}"),
    }
}

fn flag_value(host: &mut Lv2Host, rt: &FakeRuntime, src: UnitId, id: u32) -> u64 {
    let r = host.dispatch(
        Lv2Request::EventFlagGet {
            id,
            flags_ptr: OUT_PTR,
        },
        src,
        rt,
    );
    match &r {
        Lv2Dispatch::Immediate {
            code: 0,
            effects: e,
        } => extract_write_u64(&e[0]),
        other => panic!("expected Immediate(0), got {other:?}"),
    }
}

#[test]
fn event_flag_create_refusals_answer_and_leave_the_id_word_as_on_the_console() {
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    // (id_ptr, attr_ptr, answer slot, id word slot): classes 1 to 4.
    let cases = [
        (0, FLAG_ATTR_PRIO_PTR, 3, None),
        (ID_PTR, 0, 4, Some(5)),
        (ID_PTR, ZEROED_SYNC_ATTR_PTR, 7, Some(8)),
    ];
    for (id_ptr, attr_ptr, answer, id_word) in cases {
        let (mut host, rt, src) = fresh_host();
        let r = host.dispatch(
            Lv2Request::EventFlagCreate {
                id_ptr,
                attr_ptr,
                init: 0,
            },
            src,
            &rt,
        );
        assert_eq!(code_of(&r), rc(&slots, answer), "slot {answer}");
        if let Some(word) = id_word {
            assert_eq!(slots[word], CGEF_OUT_SENTINEL32, "id word on the console");
            assert!(
                immediate_effects(&r).is_empty(),
                "slot {answer} stores nothing"
            );
        }
    }
}

#[test]
fn event_flag_create_stores_the_wide_initial_value_get_reads_back() {
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, INIT_A);
    assert_eq!(rc(&slots, 10), 0);
    assert_eq!(flag_value(&mut host, &rt, src, id), slots[11]);
}

#[test]
fn event_flag_calls_on_dead_ids_answer_as_on_the_console() {
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    let (mut host, rt, src) = fresh_host();
    let destroyed = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, 0);
    let first = host.dispatch(Lv2Request::EventFlagDestroy { id: destroyed }, src, &rt);
    assert_eq!(code_of(&first), rc(&slots, 16));
    let cases = [
        (Lv2Request::EventFlagDestroy { id: BAD_ID }, 13),
        (Lv2Request::EventFlagDestroy { id: 0 }, 14),
        (Lv2Request::EventFlagDestroy { id: destroyed }, 17),
        (Lv2Request::EventFlagSet { id: 0, bits: 1 }, 41),
        (
            Lv2Request::EventFlagClear {
                id: 0,
                bits: u64::MAX,
            },
            52,
        ),
        (
            Lv2Request::EventFlagClear {
                id: BAD_ID,
                bits: u64::MAX,
            },
            53,
        ),
    ];
    for (request, slot) in cases {
        let r = host.dispatch(request, src, &rt);
        assert_eq!(code_of(&r), rc(&slots, slot), "{request:?}");
    }
    // Classes 27 and 28: a get on id 0 stores 0 through its value word.
    let r = host.dispatch(
        Lv2Request::EventFlagGet {
            id: 0,
            flags_ptr: OUT_PTR,
        },
        src,
        &rt,
    );
    assert_eq!(code_of(&r), rc(&slots, 75), "get on id 0");
    let [write] = immediate_effects(&r) else {
        panic!("get on id 0: one store, got {r:?}");
    };
    assert_eq!(extract_write_u64(write), slots[76], "get on id 0");
    // Class 24: a cancel on a dead id stores 0 through its count word.
    for (id, answer, count) in [(0, 66, 67), (BAD_ID, 68, 69)] {
        let r = host.dispatch(
            Lv2Request::EventFlagCancel {
                id,
                num_ptr: OUT_PTR,
            },
            src,
            &rt,
        );
        assert_eq!(code_of(&r), rc(&slots, answer), "cancel on {id:#x}");
        let [write] = immediate_effects(&r) else {
            panic!("cancel on {id:#x}: one store, got {r:?}");
        };
        assert_eq!(u64::from(extract_write_u32(write)), slots[count]);
    }
}

#[test]
fn event_flag_get_with_a_null_value_pointer_answers_as_on_the_console() {
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, INIT_A);
    let r = host.dispatch(Lv2Request::EventFlagGet { id, flags_ptr: 0 }, src, &rt);
    assert_eq!(code_of(&r), rc(&slots, 74));
}

#[test]
fn event_flag_bad_modes_answer_and_zero_the_result_as_on_the_console() {
    // Classes 11 to 13: (call, mode register, answer slot). The calls
    // decode the probe's registers, so classes 11 and 12 pass all 64
    // mode bits set.
    use cellgov_ps3_abi::lv2::syscall::{EVENT_FLAG_TRY_WAIT, EVENT_FLAG_WAIT};
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, INIT_A);
    let cases = [
        (EVENT_FLAG_WAIT, u64::MAX, 21),
        (EVENT_FLAG_TRY_WAIT, u64::MAX, 23),
        (EVENT_FLAG_TRY_WAIT, MODE_CLEAR_REQ | MODE_AND | MODE_OR, 25),
    ];
    for (number, mode, answer) in cases {
        let regs = [
            u64::from(id),
            SUBSET_A,
            mode,
            u64::from(OUT_PTR),
            100_000,
            0,
            0,
            0,
        ];
        let request = crate::request::classify(number, &regs);
        let r = host.dispatch(request, src, &rt);
        assert_eq!(code_of(&r), rc(&slots, answer), "{request:?}");
        let [write] = immediate_effects(&r) else {
            panic!("{request:?}: one store, got {r:?}");
        };
        assert_eq!(extract_write_u64(write), slots[answer + 1], "{request:?}");
    }
}

#[test]
fn event_flag_wait_on_an_empty_pattern_matches_at_once_with_the_value() {
    // Class 9: an AND wait for no bit is met at once, and its result is
    // the flag's value.
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, INIT_A);
    let r = host.dispatch(
        Lv2Request::EventFlagWait {
            id,
            bits: 0,
            mode: MODE_AND,
            result_ptr: OUT_PTR,
            timeout: 100_000,
        },
        src,
        &rt,
    );
    assert_eq!(code_of(&r), rc(&slots, 18));
    let [write] = immediate_effects(&r) else {
        panic!("one store, got {r:?}");
    };
    assert_eq!(extract_write_u64(write), slots[19]);
    assert!(host.event_flags().lookup(id).unwrap().waiters().is_empty());
}

#[test]
fn event_flag_wait_accepts_a_null_result_pointer() {
    // Class 10: the wait is met at once, answers as on the console,
    // and stores nothing. Class 17, the trywait, runs on flag D in the
    // trywait test below, as the probe runs it.
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, INIT_A);
    let request = Lv2Request::EventFlagWait {
        id,
        bits: SUBSET_A,
        mode: MODE_AND,
        result_ptr: 0,
        timeout: 100_000,
    };
    let r = host.dispatch(request, src, &rt);
    assert_eq!(code_of(&r), rc(&slots, 20), "{request:?}");
    assert!(
        immediate_effects(&r).is_empty(),
        "{request:?} stores nothing"
    );
}

#[test]
fn event_flag_trywait_refuses_an_unmet_pattern_and_clears_a_met_one() {
    // Classes 14 to 16, then 17: (flag, pattern, mode, answer slot,
    // value slot).
    // An OR trywait for no bit is refused. A clearing OR trywait that
    // matches reports the value before the clear and drops only the
    // bits it named; the same trywait again is refused.
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    const VAL_D: u64 = 0x8000_0003_0000_0005;
    const PTN_D: u64 = 0x0000_0002_0000_0004;
    let (mut host, rt, src) = fresh_host();
    let id_a = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, INIT_A);
    let id_d = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, VAL_D);
    let clear_or = MODE_CLEAR_REQ | MODE_OR;
    for (id, bits, mode, answer, value) in [
        (id_a, 0, MODE_OR, 27, Some(29)),
        (id_d, PTN_D, clear_or, 32, Some(34)),
        (id_d, PTN_D, clear_or, 36, None),
    ] {
        let request = Lv2Request::EventFlagTryWait {
            id,
            bits,
            mode,
            result_ptr: OUT_PTR,
        };
        let r = host.dispatch(request, src, &rt);
        assert_eq!(code_of(&r), rc(&slots, answer), "{request:?}");
        let [write] = immediate_effects(&r) else {
            panic!("{request:?}: one store, got {r:?}");
        };
        assert_eq!(extract_write_u64(write), slots[answer + 1], "{request:?}");
        if let Some(value) = value {
            assert_eq!(
                flag_value(&mut host, &rt, src, id),
                slots[value],
                "{request:?}"
            );
        }
    }
    // Class 17: on the bits class 15 left, an OR trywait with a null
    // result pointer matches, answers as on the console, stores
    // nothing and clears nothing.
    let request = Lv2Request::EventFlagTryWait {
        id: id_d,
        bits: SUBSET_A,
        mode: MODE_OR,
        result_ptr: 0,
    };
    let r = host.dispatch(request, src, &rt);
    assert_eq!(code_of(&r), rc(&slots, 38), "{request:?}");
    assert!(
        immediate_effects(&r).is_empty(),
        "{request:?} stores nothing"
    );
    assert_eq!(flag_value(&mut host, &rt, src, id_d), slots[39]);
}

#[test]
fn event_flag_set_ors_its_argument_into_the_value() {
    // Class 19: three wide sets into a value that already holds bits.
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(
        &mut host,
        &rt,
        src,
        FLAG_ATTR_PRIO_PTR,
        0x0000_0001_0000_0010,
    );
    for (bits, answer, value) in [
        (0x8000_0000_0000_0001, 43, 44),
        (0x0000_0000_F000_0000, 46, 47),
        (0x0000_0002_0000_0020, 49, 50),
    ] {
        let r = host.dispatch(Lv2Request::EventFlagSet { id, bits }, src, &rt);
        assert_eq!(code_of(&r), rc(&slots, answer), "set {bits:#x}");
        assert_eq!(
            flag_value(&mut host, &rt, src, id),
            slots[value],
            "set {bits:#x}"
        );
    }
}

#[test]
fn event_flag_clear_keeps_the_bits_its_argument_names() {
    // Classes 21 to 23: (value, pattern, answer slot, value slot).
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    for (init, bits, answer, value) in [
        (0xF0F0_F0F0_0F0F_0F0F, 0xFFFF_0000_FFFF_0000, 55, 56),
        (0x00FF_00FF_00FF_00FF, 0, 59, 60),
        (0x00FF_00FF_00FF_00FF, u64::MAX, 63, 64),
    ] {
        let (mut host, rt, src) = fresh_host();
        let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, init);
        let r = host.dispatch(Lv2Request::EventFlagClear { id, bits }, src, &rt);
        assert_eq!(code_of(&r), rc(&slots, answer), "clear {bits:#x}");
        assert_eq!(
            flag_value(&mut host, &rt, src, id),
            slots[value],
            "clear {bits:#x}"
        );
    }
}

#[test]
fn event_flag_cancel_with_no_waiter_counts_none_and_keeps_the_value() {
    // Class 25: a cancel on a live flag that holds no waiter.
    let Some(slots) = flag_slots(FLAG_ANSWERS_PROBE) else {
        return;
    };
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, INIT_A);
    let r = host.dispatch(
        Lv2Request::EventFlagCancel {
            id,
            num_ptr: OUT_PTR,
        },
        src,
        &rt,
    );
    assert_eq!(code_of(&r), rc(&slots, 70));
    let [count] = immediate_effects(&r) else {
        panic!("one count store, got {r:?}");
    };
    assert_eq!(u64::from(extract_write_u32(count)), slots[71]);
    assert_eq!(flag_value(&mut host, &rt, src, id), slots[72]);
}

/// Parks `unit` on flag `id` and fails the test when the wait does not
/// park.
fn park_flag_waiter(
    host: &mut Lv2Host,
    rt: &FakeRuntime,
    unit: UnitId,
    id: u32,
    bits: u64,
    mode: u64,
) {
    let parked = host.dispatch(
        Lv2Request::EventFlagWait {
            id,
            bits,
            mode,
            result_ptr: 0x400,
            timeout: 1_000_000,
        },
        unit,
        rt,
    );
    assert!(
        matches!(parked, Lv2Dispatch::Block { .. }),
        "{unit:?} must park, got {parked:?}"
    );
}

/// The one waiter a set woke and the value it handed that waiter.
fn single_wake(r: Lv2Dispatch, what: &str) -> (u32, UnitId, u64) {
    let Lv2Dispatch::WakeAndReturn {
        code,
        woken_unit_ids,
        response_updates,
        ..
    } = r
    else {
        panic!("{what}: expected WakeAndReturn, got {r:?}");
    };
    let [woken] = woken_unit_ids[..] else {
        panic!("{what}: one waiter woken, got {woken_unit_ids:?}");
    };
    let [(_, PendingResponse::EventFlagWake { observed, .. })] = response_updates[..] else {
        panic!("{what}: one wake response, got {response_updates:?}");
    };
    (code as u32, woken, observed)
}

#[test]
fn event_flag_and_waiter_wakes_only_on_the_set_that_completes_its_pattern() {
    // Class 29: one AND waiter for three bits spread over both 32-bit
    // halves. The first two sets leave it parked; the third wakes it
    // with the whole pattern, and the flag keeps every bit.
    let Some(slots) = flag_slots(FLAG_WAKE_PROBE) else {
        return;
    };
    const BITS: [u64; 3] = [0x4, 0x0000_0001_0000_0000, 0x8000_0000_0000_0000];
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, 0);
    assert_eq!(rc(&slots, 3), 0);
    let waiter = UnitId::new(1);
    spawn_thread(&mut host, waiter);
    park_flag_waiter(&mut host, &rt, waiter, id, BITS.iter().sum(), MODE_AND);
    // (set, answer slot, done word slot): done 0 means still parked.
    for (bits, answer, done) in [(BITS[0], 5, 6), (BITS[1], 7, 8)] {
        assert_eq!(slots[done], 0, "set {bits:#x} leaves the waiter parked");
        let r = host.dispatch(Lv2Request::EventFlagSet { id, bits }, src, &rt);
        assert_eq!(code_of(&r), rc(&slots, answer), "set {bits:#x}");
        assert!(immediate_effects(&r).is_empty(), "set {bits:#x}");
    }
    assert_eq!(slots[10], 1, "the last set wakes the waiter");
    let r = host.dispatch(Lv2Request::EventFlagSet { id, bits: BITS[2] }, src, &rt);
    let (code, woken, observed) = single_wake(r, "set 3");
    assert_eq!(code, rc(&slots, 9));
    assert_eq!(woken, waiter);
    assert_eq!(observed, slots[12]);
    assert_eq!(flag_value(&mut host, &rt, src, id), slots[13]);
}

#[test]
fn event_flag_clearing_or_wake_keeps_the_bits_outside_the_pattern() {
    // Class 31: the flag starts with a bit outside the collector's
    // pattern. Each worker sets one pattern bit; each wake hands the
    // collector that bit plus the extra one, then clears only the
    // pattern, so the extra bit stays. The collector parks again after
    // each wake.
    let Some(slots) = flag_slots(FLAG_WAKE_PROBE) else {
        return;
    };
    const EXTRA: u64 = 0x4000_0000_0000_0000;
    const BITS: [u64; 3] = [0x2, 0x4, 0x0000_0001_0000_0000];
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, EXTRA);
    assert_eq!(rc(&slots, 51), 0);
    let collector = UnitId::new(1);
    spawn_thread(&mut host, collector);
    for (k, bits) in BITS.into_iter().enumerate() {
        park_flag_waiter(
            &mut host,
            &rt,
            collector,
            id,
            BITS.iter().sum(),
            MODE_CLEAR_REQ | MODE_OR,
        );
        let worker = UnitId::new(2 + k as u64);
        spawn_thread(&mut host, worker);
        let r = host.dispatch(Lv2Request::EventFlagSet { id, bits }, worker, &rt);
        let (code, woken, observed) = single_wake(r, &format!("worker {k}"));
        assert_eq!(code, rc(&slots, 56 + k), "worker {k} set");
        assert_eq!(woken, collector, "worker {k}");
        assert_eq!(observed, slots[62 + k], "wake {k} result");
        assert_eq!(
            flag_value(&mut host, &rt, src, id),
            slots[65 + k],
            "after wake {k}"
        );
    }
}

#[test]
fn event_flag_set_wakes_fifo_waiters_in_park_order() {
    // Class 33: three waiters on a FIFO flag park in order, each for
    // bit 3 with the clear-requested-bits rule; each set hands the bit
    // to one waiter. Slot 116 + i names the waiter (1-based) that the
    // i-th set woke. Class 32, the same arrangement on a flag of the
    // priority protocol, is left out: the console wakes by thread
    // priority there and CellGov in park order, and the microtest case
    // holds that divergence.
    let Some(slots) = flag_slots(FLAG_WAKE_PROBE) else {
        return;
    };
    const BIT: u64 = 0x8;
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_FIFO_PTR, 0);
    let waiters = [UnitId::new(1), UnitId::new(2), UnitId::new(3)];
    for (k, &unit) in waiters.iter().enumerate() {
        spawn_thread(&mut host, unit);
        let parked = host.dispatch(
            Lv2Request::EventFlagWait {
                id,
                bits: BIT,
                mode: MODE_CLEAR_REQ | MODE_OR,
                result_ptr: 0x400 + 8 * k as u32,
                timeout: 1_000_000,
            },
            unit,
            &rt,
        );
        assert!(
            matches!(parked, Lv2Dispatch::Block { .. }),
            "waiter {k} must park, got {parked:?}"
        );
    }
    for i in 0..waiters.len() {
        let r = host.dispatch(Lv2Request::EventFlagSet { id, bits: BIT }, src, &rt);
        let Lv2Dispatch::WakeAndReturn {
            code,
            woken_unit_ids,
            response_updates,
            ..
        } = r
        else {
            panic!("set {i}: expected WakeAndReturn, got {r:?}");
        };
        assert_eq!(code as u32, rc(&slots, 113 + i), "set {i}");
        let [woken] = woken_unit_ids[..] else {
            panic!("set {i}: one waiter woken, got {woken_unit_ids:?}");
        };
        let k = waiters.iter().position(|&w| w == woken).expect("a waiter");
        assert_eq!((k + 1) as u64, slots[116 + i], "set {i}");
        let [(_, PendingResponse::EventFlagWake { observed, .. })] = response_updates[..] else {
            panic!("set {i}: one wake response, got {response_updates:?}");
        };
        assert_eq!(observed, slots[122 + k], "waiter {k} result");
        assert_eq!(
            flag_value(&mut host, &rt, src, id),
            slots[125 + i],
            "after set {i}"
        );
    }
}

#[test]
fn event_flag_cancel_counts_the_parked_waiters_and_hands_each_the_value() {
    // Classes 34 and 35: two waiters park for a bit the flag never
    // gains. The cancel reports both, hands each the flag's value, and
    // leaves the value alone.
    let Some(slots) = flag_slots(FLAG_WAKE_PROBE) else {
        return;
    };
    const VALUE: u64 = 0x20;
    const BIT: u64 = 0x0000_0002_0000_0000;
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, VALUE);
    let parked = [UnitId::new(1), UnitId::new(2)];
    for (k, &unit) in parked.iter().enumerate() {
        spawn_thread(&mut host, unit);
        let r = host.dispatch(
            Lv2Request::EventFlagWait {
                id,
                bits: BIT,
                mode: MODE_AND,
                result_ptr: 0x400 + 8 * k as u32,
                timeout: 0,
            },
            unit,
            &rt,
        );
        assert!(
            matches!(r, Lv2Dispatch::Block { .. }),
            "waiter {k} must park, got {r:?}"
        );
    }
    let cancelled = host.dispatch(
        Lv2Request::EventFlagCancel {
            id,
            num_ptr: OUT_PTR,
        },
        src,
        &rt,
    );
    let Lv2Dispatch::WakeAndReturn {
        code,
        woken_unit_ids,
        response_updates,
        effects,
    } = cancelled
    else {
        panic!("expected WakeAndReturn, got {cancelled:?}");
    };
    assert_eq!(code as u32, rc(&slots, 141));
    assert_eq!(woken_unit_ids, parked.to_vec());
    let [count] = &effects[..] else {
        panic!("one count store, got {effects:?}");
    };
    assert_eq!(u64::from(extract_write_u32(count)), slots[142]);
    assert_eq!(response_updates.len(), parked.len());
    for (k, (_, resp)) in response_updates.iter().enumerate() {
        let PendingResponse::EventFlagCancelWake { observed, .. } = resp else {
            panic!("waiter {k}: expected EventFlagCancelWake, got {resp:?}");
        };
        assert_eq!(*observed, slots[147 + k], "waiter {k} result");
    }
    assert_eq!(flag_value(&mut host, &rt, src, id), slots[143]);
}

#[test]
fn event_flag_one_set_bit_satisfies_only_the_first_of_two_clearing_trywaits() {
    // Class 36: the main thread sets one bit, then two threads trywait
    // for it with the clear-requested-bits rule. The dispatcher sees the
    // two trywaits one after the other. The scheduler picks the order;
    // on the console thread 0 (higher priority, and released first)
    // trywaited first, so the test runs that order.
    let Some(slots) = flag_slots(FLAG_WAKE_PROBE) else {
        return;
    };
    const BIT: u64 = 0x40;
    let (mut host, rt, src) = fresh_host();
    let id = create_flag(&mut host, &rt, src, FLAG_ATTR_PRIO_PTR, 0);
    assert_eq!(rc(&slots, 154), 0);
    let set = host.dispatch(Lv2Request::EventFlagSet { id, bits: BIT }, src, &rt);
    assert_eq!(code_of(&set), rc(&slots, 157));
    // (thread, answer slot, result word slot)
    for (k, answer, result) in [(0u64, 158, 160), (1, 159, 161)] {
        let unit = UnitId::new(1 + k);
        spawn_thread(&mut host, unit);
        let r = host.dispatch(
            Lv2Request::EventFlagTryWait {
                id,
                bits: BIT,
                mode: MODE_CLEAR_REQ | MODE_OR,
                result_ptr: OUT_PTR,
            },
            unit,
            &rt,
        );
        assert_eq!(code_of(&r), rc(&slots, answer), "thread {k}");
        let [write] = immediate_effects(&r) else {
            panic!("thread {k}: one store, got {r:?}");
        };
        assert_eq!(extract_write_u64(write), slots[result], "thread {k}");
    }
    assert_eq!(flag_value(&mut host, &rt, src, id), slots[164]);
}

// ---------------------------------------------------------------
// lv2_process_object_counts: byte offsets, from its `ppu/layout.h`
// ---------------------------------------------------------------

const COUNTS_PROBE: &str = "lv2_process_object_counts";

const LPO_OFF_PSFO_RC: usize = 64 + 8 * 29 + 8 * 14;
const LPO_OFF_PSFO_BUF: usize = LPO_OFF_PSFO_RC + 16;
const LPO_PSFO_BYTES: usize = 256;
const LPO_OFF_SNAP: usize = LPO_OFF_PSFO_BUF + LPO_PSFO_BYTES;
const LPO_CLASSES: usize = 24;

/// The count snapshot `s` read for the class at index `c` of the probe's
/// `lpo_class_ids`. The console writes the count as a 32-bit word into
/// the first half of the 8-byte slot.
fn snapshot_count(payload: &[u8], s: usize, c: usize) -> u32 {
    payload_u32(payload, LPO_OFF_SNAP + s * 16 * LPO_CLASSES + c * 16 + 8)
}

/// The `TITLE_ID` of the PARAM.SFO the console runner installs each
/// microtest under: the `CGOV_PS3_APPID` default of
/// `tests/micro/support/common/package_ps3.sh`, which writes it over the
/// template's.
const RUNNER_TITLE_ID: &str = "CGOV00001";

/// `tests/micro/lv2/lv2_paramsfo_fields`: one PARAM.SFO query under a
/// PARAM.SFO that sets `PARENTAL_LEVEL` 5, `ATTRIBUTE` 1, `APP_VER`
/// "02.34" and `VERSION` "03.45". Its `TITLE_ID` stays the runner's.
const PSFO_FIELDS_PROBE: &str = "lv2_paramsfo_fields";

/// One PARAM.SFO query probe: where its payload holds the call's return
/// code (an 8-byte slot) and the 256 buffer bytes.
struct ParamsfoProbe {
    probe: &'static str,
    rc_slot: usize,
    buf: usize,
}

/// The probes, sorted by name.
const PARAMSFO_PROBES: [ParamsfoProbe; 2] = [
    ParamsfoProbe {
        probe: PSFO_FIELDS_PROBE,
        rc_slot: 16,
        buf: 32,
    },
    ParamsfoProbe {
        probe: COUNTS_PROBE,
        rc_slot: LPO_OFF_PSFO_RC,
        buf: LPO_OFF_PSFO_BUF,
    },
];

#[test]
fn process_get_paramsfo_writes_the_console_record_for_the_title() {
    // The console writes 64 bytes and leaves the rest of the 256-byte
    // buffer at the probe's 0xA5 preset.
    for case in &PARAMSFO_PROBES {
        let Some(payload) = console_payload(case.probe) else {
            continue;
        };
        let console = &payload[case.buf..case.buf + LPO_PSFO_BYTES];
        let written = console
            .iter()
            .rposition(|&b| b != 0xA5)
            .map_or(0, |i| i + 1);
        let (mut host, rt, src) = fresh_host();
        host.set_title_id(RUNNER_TITLE_ID);
        let r = host.dispatch(
            Lv2Request::ProcessGetParamsfo { buf_ptr: OUT_PTR },
            src,
            &rt,
        );
        let console_rc = u64::from(payload_u32(&payload, case.rc_slot)) << 32
            | u64::from(payload_u32(&payload, case.rc_slot + 4));
        assert_eq!(u64::from(code_of(&r)), console_rc, "{}", case.probe);
        let [Effect::SharedWriteIntent { range, bytes, .. }] = immediate_effects(&r) else {
            panic!("{}: one shared write, got {r:?}", case.probe);
        };
        assert_eq!(written, 64, "{}", case.probe);
        // The record starts at the first byte of the caller's buffer.
        assert_eq!(
            *range,
            ByteRange::contiguous_u32(OUT_PTR, 64),
            "{}",
            case.probe
        );
        assert_eq!(bytes.bytes(), &console[..written], "{}", case.probe);
    }
}

#[test]
fn process_get_paramsfo_refuses_a_null_buffer_with_nothing_written() {
    let Some(payload) = console_payload(COUNTS_PROBE) else {
        return;
    };
    let console_rc = u64::from(payload_u32(&payload, LPO_OFF_PSFO_RC + 8)) << 32
        | u64::from(payload_u32(&payload, LPO_OFF_PSFO_RC + 12));
    let (mut host, rt, src) = fresh_host();
    let r = host.dispatch(Lv2Request::ProcessGetParamsfo { buf_ptr: 0 }, src, &rt);
    let Lv2Dispatch::Immediate { code, effects } = &r else {
        panic!("expected Immediate, got {r:?}");
    };
    assert_eq!(*code, console_rc);
    assert!(effects.is_empty(), "no store, got {effects:?}");
}

#[test]
fn process_object_counts_rise_on_create_and_fall_on_destroy() {
    // Snapshots 17 to 21 bracket one semaphore create and destroy, then
    // one event flag create and destroy. The semaphore class is index
    // 21 and the event flag class index 23 of `lpo_class_ids`.
    let Some(payload) = console_payload(COUNTS_PROBE) else {
        return;
    };
    use cellgov_ps3_abi::lv2::process::{SYS_EVENT_FLAG_OBJECT, SYS_SEMAPHORE_OBJECT};
    let (mut host, rt, src) = fresh_host();
    let count = |host: &mut Lv2Host, rt: &FakeRuntime, class_id: u32| -> u32 {
        let r = host.dispatch(
            Lv2Request::ProcessGetNumberOfObject {
                class_id,
                count_out_ptr: OUT_PTR,
            },
            src,
            rt,
        );
        match &r {
            Lv2Dispatch::Immediate {
                code: 0,
                effects: e,
            } => extract_write_u32(&e[0]),
            other => panic!("expected Immediate(0), got {other:?}"),
        }
    };

    assert_eq!(
        count(&mut host, &rt, SYS_SEMAPHORE_OBJECT),
        snapshot_count(&payload, 17, 21)
    );
    let sem = create_semaphore(&mut host, &rt, src, 0, 1);
    assert_eq!(
        count(&mut host, &rt, SYS_SEMAPHORE_OBJECT),
        snapshot_count(&payload, 18, 21)
    );
    assert_eq!(
        code_of(&host.dispatch(Lv2Request::SemaphoreDestroy { id: sem }, src, &rt)),
        0
    );
    assert_eq!(
        count(&mut host, &rt, SYS_SEMAPHORE_OBJECT),
        snapshot_count(&payload, 19, 21)
    );

    assert_eq!(
        count(&mut host, &rt, SYS_EVENT_FLAG_OBJECT),
        snapshot_count(&payload, 19, 23)
    );
    let flag = create_flag(&mut host, &rt, src, VALID_SYNC_ATTR_PTR, 0);
    assert_eq!(
        count(&mut host, &rt, SYS_EVENT_FLAG_OBJECT),
        snapshot_count(&payload, 20, 23)
    );
    assert_eq!(
        code_of(&host.dispatch(Lv2Request::EventFlagDestroy { id: flag }, src, &rt)),
        0
    );
    assert_eq!(
        count(&mut host, &rt, SYS_EVENT_FLAG_OBJECT),
        snapshot_count(&payload, 21, 23)
    );
}

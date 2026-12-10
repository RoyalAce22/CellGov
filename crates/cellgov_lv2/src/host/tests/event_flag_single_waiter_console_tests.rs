//! A second `sys_event_flag_wait` (85) on a flag that already has a
//! parked waiter, held against the `lv2_event_flag_single_waiter`
//! capture. The probe runs it on a single-waiter flag and on a
//! multiple-waiter flag.
//!
//! Each test compares eight words:
//!
//! - whether the second wait returned at once, and its code
//! - the set's code
//! - whether the set woke the first waiter
//! - both waiters' codes
//! - a later timed wait's code
//! - the destroy's code
//!
//! A wait that the set does not wake returns when its timeout fires.
//! The test calls [`Lv2Host::expire_wait`] with the reason the wait
//! parked with.
//!
//! The `lv2_event_flag_single_waiter_match` capture holds what that
//! capture does not record: a wait that the flag meets at once while a
//! waiter is parked, and what the refused wait stores through the
//! result pointer.

use super::*;
use crate::dispatch::Lv2BlockReason;
use crate::host::test_support::{
    console_payload, extract_write_u32, payload_u32, seed_primary_ppu, FakeRuntime,
};
use crate::ppu_thread::PpuThreadAttrs;
use crate::request::Lv2Request;
use cellgov_ps3_abi::lv2::sync::{
    event_flag_attribute as layout, event_flag_wait_mode as wait_mode, SYS_SYNC_FIFO,
    SYS_SYNC_NOT_PROCESS_SHARED, SYS_SYNC_WAITER_MULTIPLE, SYS_SYNC_WAITER_SINGLE,
};

const PROBE: &str = "lv2_event_flag_single_waiter";

/// The probe that waits on a single-waiter flag a thread is parked on.
const MATCH_PROBE: &str = "lv2_event_flag_single_waiter_match";

/// The word the match probe sets its result word to before each wait.
const MATCH_SENTINEL: u64 = 0xA5A5_A5A5_A5A5_A5A5;

/// The word the probe records for a wait that had not returned.
const NOT_RETURNED: u32 = 0xFFFF_FFFF;

const ATTR_PTR: u32 = 0x800;

const MAIN: UnitId = UnitId::new(0);

const WAITER_A: UnitId = UnitId::new(1);

const WAITER_B: UnitId = UnitId::new(2);

/// The probe's flag types, in payload order.
const TYPES: [u32; 2] = [SYS_SYNC_WAITER_SINGLE, SYS_SYNC_WAITER_MULTIPLE];

fn code_of(d: &Lv2Dispatch) -> u32 {
    match d {
        Lv2Dispatch::Immediate { code, .. } | Lv2Dispatch::WakeAndReturn { code, .. } => {
            *code as u32
        }
        other => panic!("expected an answer, got {other:?}"),
    }
}

/// The return code a woken or expired waiter reads in r3.
fn waiter_rc(update: &PendingResponse) -> u32 {
    match update {
        PendingResponse::EventFlagWake { .. } => 0,
        PendingResponse::ReturnCode { code } => *code as u32,
        other => panic!("expected a wake or a return code, got {other:?}"),
    }
}

/// A host with the main thread and the two waiters, and guest memory
/// that holds an attribute block of flag type `kind` at [`ATTR_PTR`].
fn world(kind: u32) -> (Lv2Host, FakeRuntime) {
    let mut mem = cellgov_mem::GuestMemory::new(0x10000);
    for (off, word) in [
        (layout::PROTOCOL_OFFSET, SYS_SYNC_FIFO),
        (layout::PSHARED_OFFSET, SYS_SYNC_NOT_PROCESS_SHARED),
        (layout::TYPE_OFFSET, kind),
    ] {
        let at = u64::from(ATTR_PTR) + off as u64;
        mem.apply_commit(
            cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(at), 4).unwrap(),
            &word.to_be_bytes(),
        )
        .unwrap();
    }
    let mut host = Lv2Host::new();
    seed_primary_ppu(&mut host, MAIN);
    for (i, unit) in [WAITER_A, WAITER_B].into_iter().enumerate() {
        host.ppu_threads_mut()
            .create(
                unit,
                PpuThreadAttrs {
                    entry: 0x10_1000,
                    arg: 0,
                    stack_base: 0xD001_0000 + 0x1_0000 * i as u32,
                    stack_size: 0x4000,
                    priority: 1000,
                    tls_base: 0,
                },
            )
            .unwrap();
    }
    (host, FakeRuntime::with_memory(mem))
}

/// CellGov's eight record words for a flag of type `kind`, in the
/// order of the manifest's record layout.
fn cellgov_record(kind: u32) -> [u32; 8] {
    let (mut host, rt) = world(kind);
    let id = match host.dispatch(
        Lv2Request::EventFlagCreate {
            id_ptr: 0x100,
            attr_ptr: ATTR_PTR,
            init: 0,
        },
        MAIN,
        &rt,
    ) {
        Lv2Dispatch::Immediate { code: 0, effects } => extract_write_u32(&effects[0]),
        other => panic!("expected Immediate(0), got {other:?}"),
    };
    let wait = |bits: u64, result_ptr: u32, timeout: u64| Lv2Request::EventFlagWait {
        id,
        bits,
        mode: u64::from(wait_mode::OR),
        result_ptr,
        timeout,
    };

    let reason_a: Lv2BlockReason = match host.dispatch(wait(1, 0x300, 1_000_000), WAITER_A, &rt) {
        Lv2Dispatch::Block { reason, .. } => reason,
        other => panic!("waiter A parks on an empty flag, got {other:?}"),
    };
    let b = host.dispatch(wait(2, 0x308, 200_000), WAITER_B, &rt);
    let (b_early, b_early_rc, reason_b) = match b {
        Lv2Dispatch::Block { reason, .. } => (0, NOT_RETURNED, Some(reason)),
        ref answered => (1, code_of(answered), None),
    };

    let set = host.dispatch(Lv2Request::EventFlagSet { id, bits: 3 }, MAIN, &rt);
    let set_rc = code_of(&set);
    let woken = |unit: UnitId| match &set {
        Lv2Dispatch::WakeAndReturn {
            response_updates, ..
        } => response_updates
            .iter()
            .find_map(|(u, r)| (*u == unit).then(|| waiter_rc(r))),
        _ => None,
    };
    let a_woken = woken(WAITER_A);
    let a_rc = a_woken.unwrap_or_else(|| {
        let expired = host.expire_wait(reason_a, WAITER_A, GuestTicks::ZERO);
        waiter_rc(&expired.response_updates[0].1)
    });
    let b_rc = match reason_b {
        None => b_early_rc,
        Some(reason) => woken(WAITER_B).unwrap_or_else(|| {
            let expired = host.expire_wait(reason, WAITER_B, GuestTicks::ZERO);
            waiter_rc(&expired.response_updates[0].1)
        }),
    };

    let main_wait_rc = match host.dispatch(wait(4, 0x310, 20_000), MAIN, &rt) {
        Lv2Dispatch::Block { reason, .. } => {
            let expired = host.expire_wait(reason, MAIN, GuestTicks::ZERO);
            waiter_rc(&expired.response_updates[0].1)
        }
        ref answered => code_of(answered),
    };
    let destroy_rc = code_of(&host.dispatch(Lv2Request::EventFlagDestroy { id }, MAIN, &rt));
    [
        b_early,
        b_early_rc,
        set_rc,
        u32::from(a_woken.is_some()),
        a_rc,
        b_rc,
        main_wait_rc,
        destroy_rc,
    ]
}

fn assert_case_matches_console(index: usize) {
    let payload = console_payload(PROBE)
        .unwrap_or_else(|| panic!("{PROBE}: no capture under the reference profile"));
    assert_eq!(
        (payload_u32(&payload, 0), payload_u32(&payload, 4)),
        (0, 0),
        "the probe ran every step"
    );
    let kind = TYPES[index];
    let at = 8 + 32 * index;
    let console: [u32; 8] = std::array::from_fn(|w| payload_u32(&payload, at + 4 * w));
    assert_eq!(
        cellgov_record(kind),
        console,
        "type {kind:#x}: [B returned early, its early rc, set rc, A woken by the set, \
         A rc, B rc, main's timed wait rc, destroy rc]"
    );
}

#[test]
fn a_second_wait_on_a_single_waiter_flag_answers_as_the_console_does() {
    assert_case_matches_console(0);
}

#[test]
fn a_second_wait_on_a_multiple_waiter_flag_answers_as_the_console_does() {
    assert_case_matches_console(1);
}

/// Whether waiter A is still the one waiter parked on flag `id`.
fn a_still_parked(host: &Lv2Host, id: u32) -> bool {
    host.event_flags().lookup(id).map(|e| e.waiters().len()) == Some(1)
}

/// The result word a probe wait leaves behind: what the dispatch's
/// effects store through the result pointer, or the probe's sentinel
/// when the wait stored nothing.
fn stored_word(answer: &Lv2Dispatch) -> u64 {
    let Lv2Dispatch::Immediate { effects, .. } = answer else {
        panic!("expected an answer, got {answer:?}");
    };
    match effects.as_slice() {
        [] => MATCH_SENTINEL,
        [Effect::SharedWriteIntent { bytes, .. }] => {
            u64::from_be_bytes(bytes.bytes().try_into().expect("an 8-byte result"))
        }
        other => panic!("expected at most one result store, got {other:?}"),
    }
}

/// CellGov's twelve words for the `lv2_event_flag_single_waiter_match`
/// probe, from the first set's code on, in the order of its payload.
fn cellgov_match_record() -> [u32; 12] {
    let (mut host, rt) = world(SYS_SYNC_WAITER_SINGLE);
    let id = match host.dispatch(
        Lv2Request::EventFlagCreate {
            id_ptr: 0x100,
            attr_ptr: ATTR_PTR,
            init: 0,
        },
        MAIN,
        &rt,
    ) {
        Lv2Dispatch::Immediate { code: 0, effects } => extract_write_u32(&effects[0]),
        other => panic!("expected Immediate(0), got {other:?}"),
    };
    let wait = |bits: u64, result_ptr: u32, timeout: u64| Lv2Request::EventFlagWait {
        id,
        bits,
        mode: u64::from(wait_mode::OR),
        result_ptr,
        timeout,
    };
    assert!(
        matches!(
            host.dispatch(wait(4, 0x300, 1_000_000), WAITER_A, &rt),
            Lv2Dispatch::Block { .. }
        ),
        "waiter A parks on an empty flag"
    );
    let first_set = host.dispatch(Lv2Request::EventFlagSet { id, bits: 2 }, MAIN, &rt);
    let a_after_first_set = u32::from(!a_still_parked(&host, id));
    let nomatch = host.dispatch(wait(1, 0x308, 20_000), MAIN, &rt);
    let matched = host.dispatch(wait(2, 0x308, 20_000), MAIN, &rt);
    let a_after_waits = u32::from(!a_still_parked(&host, id));
    let second_set = host.dispatch(Lv2Request::EventFlagSet { id, bits: 4 }, MAIN, &rt);
    let a_rc = match &second_set {
        Lv2Dispatch::WakeAndReturn {
            response_updates, ..
        } => response_updates
            .iter()
            .find_map(|(u, r)| (*u == WAITER_A).then(|| waiter_rc(r)))
            .unwrap_or(NOT_RETURNED),
        _ => NOT_RETURNED,
    };
    let destroy_rc = code_of(&host.dispatch(Lv2Request::EventFlagDestroy { id }, MAIN, &rt));
    let words = |v: u64| [(v >> 32) as u32, v as u32];
    let [nomatch_hi, nomatch_lo] = words(stored_word(&nomatch));
    let [matched_hi, matched_lo] = words(stored_word(&matched));
    [
        code_of(&first_set),
        a_after_first_set,
        code_of(&nomatch),
        nomatch_hi,
        nomatch_lo,
        code_of(&matched),
        matched_hi,
        matched_lo,
        a_after_waits,
        code_of(&second_set),
        a_rc,
        destroy_rc,
    ]
}

/// A wait on a single-waiter flag that already has a parked waiter
/// answers EPERM for a pattern the flag does not hold, and stores 0
/// through the result pointer. A pattern the flag holds matches first,
/// and the parked waiter stays parked through both
/// [OFW-4.93 lv2_kernel a:0x80000000000334C0-0x80000000000336AC].
#[test]
fn a_wait_on_a_taken_single_waiter_flag_answers_as_the_console_does() {
    let payload = console_payload(MATCH_PROBE)
        .unwrap_or_else(|| panic!("{MATCH_PROBE}: no capture under the reference profile"));
    assert_eq!(
        (payload_u32(&payload, 0), payload_u32(&payload, 4)),
        (0, 0),
        "the probe ran every step"
    );
    let console: [u32; 12] = std::array::from_fn(|w| payload_u32(&payload, 8 + 4 * w));
    assert_eq!(
        cellgov_match_record(),
        console,
        "[first set rc, A returned after it, no-match rc, its result word (hi, lo), \
         match rc, its result word (hi, lo), A returned after both waits, \
         second set rc, A rc, destroy rc]"
    );
}

//! The result word of a parked `sys_event_flag_wait` (85), held
//! against the `lv2_event_flag_park_result` capture.
//!
//! The probe fills the result word with a sentinel, parks a waiter on
//! an empty flag, and reads the word from a second thread while the
//! waiter is parked. Then it sets the flag and reads the word after the
//! wake.

use super::*;
use crate::host::test_support::{
    console_payload, extract_write_u32, payload_u32, seed_primary_ppu, FakeRuntime,
};
use crate::ppu_thread::PpuThreadAttrs;
use crate::request::Lv2Request;
use cellgov_ps3_abi::lv2::sync::{
    event_flag_attribute as layout, event_flag_wait_mode as wait_mode, SYS_SYNC_FIFO,
    SYS_SYNC_NOT_PROCESS_SHARED, SYS_SYNC_WAITER_MULTIPLE,
};

const PROBE: &str = "lv2_event_flag_park_result";

/// The word the probe stores in the result word before the wait.
const SENTINEL: u64 = 0xFFFF_FFFF_FFFF_FFFF;

const ATTR_PTR: u32 = 0x800;

const RESULT_PTR: u32 = 0x300;

const MAIN: UnitId = UnitId::new(0);

const WAITER: UnitId = UnitId::new(1);

fn code_of(d: &Lv2Dispatch) -> u32 {
    match d {
        Lv2Dispatch::Immediate { code, .. } | Lv2Dispatch::WakeAndReturn { code, .. } => {
            *code as u32
        }
        other => panic!("expected an answer, got {other:?}"),
    }
}

/// The result word after `effects` commit over a word that holds
/// `before`.
fn word_after(effects: &[Effect], before: u64) -> u64 {
    match effects {
        [] => before,
        [Effect::SharedWriteIntent { range, bytes, .. }] => {
            assert_eq!(
                range.start().raw(),
                u64::from(RESULT_PTR),
                "the store target"
            );
            u64::from_be_bytes(bytes.bytes().try_into().expect("an 8-byte result"))
        }
        other => panic!("expected at most one result store, got {other:?}"),
    }
}

/// A host with the main thread and the waiter, and guest memory that
/// holds a FIFO, multiple-waiter attribute block at [`ATTR_PTR`].
fn world() -> (Lv2Host, FakeRuntime) {
    let mut mem = cellgov_mem::GuestMemory::new(0x10000);
    for (off, word) in [
        (layout::PROTOCOL_OFFSET, SYS_SYNC_FIFO),
        (layout::PSHARED_OFFSET, SYS_SYNC_NOT_PROCESS_SHARED),
        (layout::TYPE_OFFSET, SYS_SYNC_WAITER_MULTIPLE),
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
    host.ppu_threads_mut()
        .create(
            WAITER,
            PpuThreadAttrs {
                entry: 0x10_1000,
                arg: 0,
                stack_base: 0xD001_0000,
                stack_size: 0x4000,
                priority: 1000,
                tls_base: 0,
            },
        )
        .unwrap();
    (host, FakeRuntime::with_memory(mem))
}

/// CellGov's eight words for the probe, from the parked result word to
/// the destroy's code, in the order of its payload.
fn cellgov_record() -> [u32; 8] {
    let (mut host, rt) = world();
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
    let wait = Lv2Request::EventFlagWait {
        id,
        bits: 1,
        mode: u64::from(wait_mode::OR),
        result_ptr: RESULT_PTR,
        timeout: 200_000,
    };
    let parked = match host.dispatch(wait, WAITER, &rt) {
        Lv2Dispatch::Block { effects, .. } => word_after(&effects, SENTINEL),
        other => panic!("the waiter parks on an empty flag, got {other:?}"),
    };
    let set = host.dispatch(Lv2Request::EventFlagSet { id, bits: 1 }, MAIN, &rt);
    let (waiter_rc, woken) = match &set {
        Lv2Dispatch::WakeAndReturn {
            response_updates, ..
        } => match response_updates.as_slice() {
            [(unit, PendingResponse::EventFlagWake { observed, .. })] if *unit == WAITER => {
                (0, *observed)
            }
            other => panic!("expected one wake of the waiter, got {other:?}"),
        },
        other => panic!("expected the set to wake the waiter, got {other:?}"),
    };
    let destroy_rc = code_of(&host.dispatch(Lv2Request::EventFlagDestroy { id }, MAIN, &rt));
    [
        (parked >> 32) as u32,
        parked as u32,
        0,
        code_of(&set),
        waiter_rc,
        (woken >> 32) as u32,
        woken as u32,
        destroy_rc,
    ]
}

#[test]
fn a_parked_wait_leaves_its_result_word_as_the_console_does() {
    let payload = console_payload(PROBE)
        .unwrap_or_else(|| panic!("{PROBE}: no capture under the reference profile"));
    assert_eq!(
        (payload_u32(&payload, 0), payload_u32(&payload, 4)),
        (0, 0),
        "the probe ran every step"
    );
    assert_eq!(payload_u32(&payload, 40), 1, "the waiter started");
    let console: [u32; 8] = std::array::from_fn(|w| payload_u32(&payload, 8 + 4 * w));
    assert_eq!(
        cellgov_record(),
        console,
        "[parked result word (hi, lo), waiter returned before the read, set rc, \
         waiter rc, result word after the wake (hi, lo), destroy rc]"
    );
}

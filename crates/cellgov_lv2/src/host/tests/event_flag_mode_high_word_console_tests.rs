//! `sys_event_flag_wait` (85) and `sys_event_flag_trywait` (86) read
//! only the low word of the id and mode registers, as the reference
//! console does in the committed captures of the
//! `lv2_event_flag_id_high_word` and `lv2_event_flag_mode_high_word`
//! probes.

use super::*;
use crate::host::test_support::{
    console_payload, extract_write_u32, fake_runtime_with_valid_sync_attr, payload_u32,
    seed_primary_ppu, VALID_SYNC_ATTR_PTR,
};
use crate::request::Lv2Request;
use cellgov_ps3_abi::lv2::syscall::{EVENT_FLAG_TRY_WAIT, EVENT_FLAG_WAIT};

const RESULT_PTR: u32 = 0x300;

/// One probe call: the syscall, the high word ORed into the id register,
/// and the mode register.
type Call = (u64, u64, u64);

/// Each probe's calls, in payload order, for 85 and then for 86.
const PROBES: [(&str, [Call; 4]); 2] = [
    (
        "lv2_event_flag_id_high_word",
        [
            (EVENT_FLAG_WAIT, 0x1_0000_0000, 0x1),
            (EVENT_FLAG_WAIT, 0xFFFF_FFFF_0000_0000, 0x1),
            (EVENT_FLAG_TRY_WAIT, 0x1_0000_0000, 0x1),
            (EVENT_FLAG_TRY_WAIT, 0xFFFF_FFFF_0000_0000, 0x1),
        ],
    ),
    (
        "lv2_event_flag_mode_high_word",
        [
            (EVENT_FLAG_WAIT, 0, 0x1_0000_0001),
            (EVENT_FLAG_WAIT, 0, 0xFFFF_FFFF_0000_0002),
            (EVENT_FLAG_TRY_WAIT, 0, 0x1_0000_0001),
            (EVENT_FLAG_TRY_WAIT, 0, 0xFFFF_FFFF_0000_0002),
        ],
    ),
];

/// The console's `(return code, result word)` for record `index`.
fn console_case(payload: &[u8], index: usize) -> (u32, u64) {
    let at = 8 + 16 * index;
    let rc = payload_u32(payload, at);
    let word = u64::from_be_bytes(payload[at + 8..at + 16].try_into().expect("8 bytes"));
    (rc, word)
}

/// Replay `calls` through `classify` on a fresh host holding one flag
/// with bit 1 set, and hold each answer to the capture of `probe`.
fn assert_matches_console(probe: &str, calls: &[Call]) {
    let payload = console_payload(probe)
        .unwrap_or_else(|| panic!("{probe}: no capture under the reference profile"));
    assert_eq!(&payload[0..8], &[0; 8], "{probe}: the probe ran every step");
    let mut host = Lv2Host::new();
    let rt = fake_runtime_with_valid_sync_attr(0x10000);
    let src = UnitId::new(0);
    seed_primary_ppu(&mut host, src);
    let created = host.dispatch(
        Lv2Request::EventFlagCreate {
            id_ptr: 0x100,
            attr_ptr: VALID_SYNC_ATTR_PTR,
            init: 0b1,
        },
        src,
        &rt,
    );
    let id = match &created {
        Lv2Dispatch::Immediate { code: 0, effects } => extract_write_u32(&effects[0]),
        other => panic!("expected Immediate(0), got {other:?}"),
    };
    for (i, &(number, id_high, mode)) in calls.iter().enumerate() {
        let regs = [
            id_high | u64::from(id),
            0b1,
            mode,
            u64::from(RESULT_PTR),
            0,
            0,
            0,
            0,
        ];
        let request = crate::request::classify(number, &regs);
        let Lv2Dispatch::Immediate { code, effects } = host.dispatch(request, src, &rt) else {
            panic!("{probe} {request:?}: expected Immediate");
        };
        let [cellgov_effects::Effect::SharedWriteIntent { range, bytes, .. }] = effects.as_slice()
        else {
            panic!("{probe} {request:?}: one result write, got {effects:?}");
        };
        assert_eq!(range.start().raw(), u64::from(RESULT_PTR), "{request:?}");
        let word = u64::from_be_bytes(bytes.bytes().try_into().expect("8 bytes"));
        assert_eq!(
            (code as u32, word),
            console_case(&payload, i),
            "{probe} {request:?}: (return code, result word)"
        );
    }
}

#[test]
fn a_wait_register_with_a_high_word_reads_its_low_word_as_the_console_does() {
    for (probe, calls) in PROBES {
        assert_matches_console(probe, &calls);
    }
}

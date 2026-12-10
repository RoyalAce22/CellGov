//! `sys_event_flag_wait` (85) and `sys_event_flag_trywait` (86) decode
//! only the low word of the mode register, as the reference console
//! does in the committed capture of the `lv2_event_flag_mode_high_word`
//! probe.

use super::*;
use crate::host::test_support::{
    console_payload, extract_write_u32, fake_runtime_with_valid_sync_attr, payload_u32,
    seed_primary_ppu, VALID_SYNC_ATTR_PTR,
};
use crate::request::Lv2Request;
use cellgov_ps3_abi::lv2::syscall::{EVENT_FLAG_TRY_WAIT, EVENT_FLAG_WAIT};

const PROBE: &str = "lv2_event_flag_mode_high_word";

const RESULT_PTR: u32 = 0x300;

/// The probe's calls, in payload order: an AND and an OR low word under
/// a set high word, for 85 and then for 86.
const CASES: [(u64, u64); 4] = [
    (EVENT_FLAG_WAIT, 0x1_0000_0001),
    (EVENT_FLAG_WAIT, 0xFFFF_FFFF_0000_0002),
    (EVENT_FLAG_TRY_WAIT, 0x1_0000_0001),
    (EVENT_FLAG_TRY_WAIT, 0xFFFF_FFFF_0000_0002),
];

/// The console's `(return code, result word)` for record `index`.
fn console_case(payload: &[u8], index: usize) -> (u32, u64) {
    let at = 8 + 16 * index;
    let rc = payload_u32(payload, at);
    let word = u64::from_be_bytes(payload[at + 8..at + 16].try_into().expect("8 bytes"));
    (rc, word)
}

#[test]
fn a_mode_register_with_a_high_word_waits_by_its_low_word_as_the_console_does() {
    let Some(payload) = console_payload(PROBE) else {
        return;
    };
    assert_eq!(&payload[0..8], &[0; 8], "the probe ran every step");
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
    for (i, &(number, mode)) in CASES.iter().enumerate() {
        let regs = [u64::from(id), 0b1, mode, u64::from(RESULT_PTR), 0, 0, 0, 0];
        let request = crate::request::classify(number, &regs);
        let Lv2Dispatch::Immediate { code, effects } = host.dispatch(request, src, &rt) else {
            panic!("{request:?}: expected Immediate");
        };
        let [cellgov_effects::Effect::SharedWriteIntent { range, bytes, .. }] = effects.as_slice()
        else {
            panic!("{request:?}: one result write, got {effects:?}");
        };
        assert_eq!(range.start().raw(), u64::from(RESULT_PTR), "{request:?}");
        let word = u64::from_be_bytes(bytes.bytes().try_into().expect("8 bytes"));
        assert_eq!(
            (code as u32, word),
            console_case(&payload, i),
            "{request:?}: (return code, result word)"
        );
    }
}

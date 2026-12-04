//! The reservation flag byte of a full PPU state record.

use super::error::*;
use super::trace_record::*;

fn state(reservation_line: Option<u64>) -> Vec<u8> {
    let mut buf = Vec::new();
    TraceRecord::PpuStateFull {
        step: 0,
        pc: 0,
        gpr: [0u64; 32],
        lr: 0,
        ctr: 0,
        xer: 0,
        cr: 0,
        reservation_line,
        fpscr: 0,
        vrsave: 0,
        fpr: [0u64; 32],
        vr: [0u128; 32],
        vscr: 0,
        supervisor: 0,
    }
    .encode(&mut buf);
    buf
}

#[test]
fn a_reservation_flag_of_0_or_1_decodes_to_no_line_or_its_address() {
    for (line, expected) in [
        (None, None),
        (Some(0x1234_5678_9ABC), Some(0x1234_5678_9ABC)),
    ] {
        let bytes = state(line);
        let Ok((
            TraceRecord::PpuStateFull {
                reservation_line, ..
            },
            used,
        )) = TraceRecord::decode(&bytes)
        else {
            panic!("a flag of 0 or 1 decodes to a PPU state record");
        };
        assert_eq!(reservation_line, expected);
        assert_eq!(used, bytes.len());
    }
}

#[test]
fn a_reservation_flag_other_than_0_or_1_is_an_invalid_bool() {
    let (none, some) = (state(None), state(Some(0)));
    let differing: Vec<usize> = (0..none.len()).filter(|&i| none[i] != some[i]).collect();
    assert_eq!(differing.len(), 1, "only the flag byte differs");
    let mut bad = some;
    bad[differing[0]] = 2;
    assert_eq!(TraceRecord::decode(&bad), Err(DecodeError::InvalidBool(2)));
}

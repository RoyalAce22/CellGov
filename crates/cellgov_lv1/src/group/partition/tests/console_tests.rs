use super::*;
use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

fn send_request(len: u64, text: &[u8; 32]) -> HypercallRequest {
    let word = |i: usize| u64::from_be_bytes(text[8 * i..8 * i + 8].try_into().expect("8"));
    HypercallRequest {
        unit: UnitId::new(0),
        number: LOGICAL_CONSOLE_SEND,
        inputs: [1, len, word(0), word(1), word(2), word(3), 0, 0],
        pc: 0x8000_0000_0000_fcd8,
        lr: 0,
        thread: None,
        problem_state: false,
        tick: GuestTicks::ZERO,
    }
}

const TEXT: &[u8; 32] = b"lv2(0): # system software ver...";

#[test]
fn a_send_gives_the_sink_the_r4_bytes_r5_holds_and_answers_the_count_in_r4() {
    let HypercallDisposition::Answered(answer) = send(&send_request(12, TEXT), None) else {
        panic!("a send of 12 bytes is answered");
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(
        answer.outputs(),
        Some([12, 0, 0, 0, 0, 0, 0]),
        "r4, and r5 to r10"
    );
    let write = answer.console.expect("a console write");
    assert_eq!(write.console, 1);
    assert_eq!(write.bytes(), b"lv2(0): # sy");
}

#[test]
fn a_send_of_32_bytes_takes_all_of_r5_to_r8() {
    let HypercallDisposition::Answered(answer) = send(&send_request(32, TEXT), None) else {
        panic!("a send of 32 bytes is answered");
    };
    assert_eq!(answer.console.expect("a write").bytes(), TEXT);
    assert_eq!(answer.outputs().map(|o| o[0]), Some(32), "r4");
}

#[test]
fn a_send_longer_than_32_bytes_at_a_gate_off_firmware_answers_the_count_and_takes_32_bytes() {
    for count in [33, 256, 0x1_0000_0000, u64::MAX] {
        let r = send_request(count, TEXT);
        let HypercallDisposition::Answered(answer) = send(&r, Some("4.93")) else {
            panic!("{count}: a 4.93 send is answered");
        };
        assert_eq!(answer.r3, 0, "{count}");
        assert_eq!(
            answer.outputs(),
            Some([count, 0, 0, 0, 0, 0, 0]),
            "{count}: r4 is the count, and r5 to r10 get 0"
        );
        assert!(answer.effects.is_empty(), "{count}: lv1 moves no byte");
        let write = answer.console.expect("a console write");
        assert_eq!(write.count, count);
        assert_eq!(write.len, 32, "{count}");
        assert_eq!(write.bytes(), TEXT, "{count}: no byte past r8");
    }
}

#[test]
fn a_send_of_at_most_32_bytes_records_its_count() {
    for count in [0, 1, 31, 32] {
        let HypercallDisposition::Answered(answer) = send(&send_request(count, TEXT), Some("4.93"))
        else {
            panic!("{count}: answered");
        };
        let write = answer.console.expect("a console write");
        assert_eq!(write.count, count);
        assert_eq!(u64::from(write.len), count);
    }
}

#[test]
fn a_send_longer_than_32_bytes_is_a_refusal_where_no_capture_shows_the_gate_off() {
    for (len, firmware) in [
        (33, None),
        (256, None),
        (u64::MAX, None),
        (33, Some("4.92")),
        (33, Some("3.55")),
    ] {
        let r = send_request(len, TEXT);
        let d = send(&r, firmware);
        assert!(
            matches!(
                d,
                HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                    number: LOGICAL_CONSOLE_SEND,
                    unit,
                    pc,
                    ..
                }) if unit == r.unit && pc == r.pc
            ),
            "{len}: {d:?}"
        );
    }
}

#[test]
fn construct_and_flush_succeed_with_no_output() {
    for d in [construct(), flush()] {
        assert_eq!(
            d,
            HypercallDisposition::Answered(HypercallAnswer::success([]))
        );
    }
}

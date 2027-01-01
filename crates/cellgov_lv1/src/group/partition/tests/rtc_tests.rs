use super::*;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

/// The kernel's `sc` for hypercall 232
/// [OFW-4.93 lv2_kernel a:0x8000000000022F74].
const KERNEL_GET_RTC_PC: u64 = 0x8000_0000_0002_2F74;

/// The time base ticks of one of lv1's milliseconds.
const MS: u64 = 79_800;

/// The last guest tick in lv1's millisecond 99, at 40 guest ticks per time-base tick.
const LAST_KEPT_TICK: u64 = (100 * MS) * 40 - 1;

/// The last time base in lv1's millisecond 99.
const LAST_KEPT_TIME_BASE: u64 = 100 * MS - 1;

fn request(tick: u64) -> HypercallRequest {
    request_after(tick, 0)
}

fn request_after(tick: u64, time_base: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: GET_RTC,
        inputs: [7; 8],
        pc: KERNEL_GET_RTC_PC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(tick),
        time_base,
    }
}

/// The answer that gives `word` and `time_base`, with r6 to r10 cleared.
fn gives(word: u64, time_base: u64) -> HypercallAnswer {
    HypercallAnswer::lv1_status(0, [word, time_base, 0, 0, 0, 0, 0])
}

/// The answer of a call that read the clock at `time_base`.
fn reads(word: u32, time_base: u64) -> HypercallAnswer {
    let mut answer = gives(u64::from(word), time_base);
    answer.push_change(PartitionChange::ClockRead(ClockRead { word, time_base }));
    answer
}

#[test]
fn a_call_in_lv1s_first_100_milliseconds_answers_0_in_r3_to_r10() {
    // lv1's kept pair and the clock of its last read are zero
    // [OFW-4.93 lv1 a:0x373E28-0x373E3F], so a call in the first 100
    // milliseconds takes the kept path [OFW-4.93 lv1 a:0x2F7670-0x2F7684].
    let rows = [
        (0, 0),
        (0, LAST_KEPT_TIME_BASE),
        (1, 0),
        (LAST_KEPT_TICK / 2, 0),
        (LAST_KEPT_TICK, 0),
        (LAST_KEPT_TICK, LAST_KEPT_TIME_BASE),
    ];
    for (tick, time_base) in rows {
        assert_eq!(
            get_rtc(&request_after(tick, time_base), None, Some("4.93")),
            HypercallDisposition::Answered(gives(0, 0)),
            "tick {tick} time base {time_base}"
        );
    }
}

#[test]
fn a_call_past_the_last_read_by_100_milliseconds_reads_the_clock() {
    // lv1 returns the reply's clock word and the time base of the reply, and
    // keeps both [OFW-4.93 lv1 a:0x2F7918-0x2F7944]. The difference of the
    // two clocks is unsigned [OFW-4.93 lv1 a:0x2F767C-0x2F7684].
    let second = 1000 * MS;
    let at = |time_base| {
        Some(ClockRead {
            word: 0xABCD,
            time_base,
        })
    };
    // Columns: the last read, the call's tick and the time base that a
    // thread read before it, then the time base and the word of the read.
    let rows = [
        (None, 0, 100 * MS, 100 * MS, 0),
        (None, LAST_KEPT_TICK, 100 * MS, 100 * MS, 0),
        (None, LAST_KEPT_TICK + 1, 0, 100 * MS, 0),
        (None, LAST_KEPT_TICK + 1, LAST_KEPT_TIME_BASE, 100 * MS, 0),
        (None, 0, second - 1, second - 1, 0),
        (None, 0, second, second, 1),
        (at(second), 0, second + 100 * MS, second + 100 * MS, 1),
        // lv1 repeats a read whose low word is 0 [OFW-4.93 lv1 a:0x2F77B0-0x2F77B8].
        (None, 0, 1 << 32, (1 << 32) + 1, 53),
        (None, 40 << 32, 0, (1 << 32) + 1, 53),
        // The divide is signed, so lv1's millisecond clock is negative from 2^63.
        (at((1 << 63) - 1), 0, 1 << 63, (1 << 63) + 1, 3_911_953_522),
    ];
    for (last, tick, time_base, read_at, word) in rows {
        assert_eq!(
            get_rtc(&request_after(tick, time_base), last, Some("4.93")),
            HypercallDisposition::Answered(reads(word, read_at)),
            "last {last:?} tick {tick} time base {time_base}"
        );
    }
}

#[test]
fn a_call_at_an_unread_firmware_is_refused() {
    for firmware in [None, Some("4.92"), Some("")] {
        for tick in [0, LAST_KEPT_TICK + 1] {
            let r = request(tick);
            assert_eq!(
                get_rtc(&r, None, firmware),
                HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                    number: GET_RTC,
                    unit: r.unit,
                    pc: r.pc,
                    what: unmodelled("a get_rtc at a firmware whose lv1 handler is not read"),
                }),
                "{firmware:?} tick {tick}"
            );
        }
    }
}

#[test]
fn the_hypervisor_keeps_the_pair_of_a_read_for_99_milliseconds() {
    let second = 1000 * MS;
    let first = 3 * second - 50 * MS;
    let rows = [
        (0, gives(0, 0)),
        (first, reads(2, first)),
        (first + 60 * MS, gives(2, first)),
        (first + 100 * MS - 1, gives(2, first)),
        (first + 100 * MS, reads(3, first + 100 * MS)),
        // A unit whose clock is a millisecond behind the read.
        (first + 99 * MS, gives(3, first + 100 * MS)),
        (first + 199 * MS, gives(3, first + 100 * MS)),
    ];
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    for (time_base, answer) in rows {
        assert_eq!(
            hv.dispatch(&request_after(0, time_base)),
            HypercallDisposition::Answered(answer),
            "time base {time_base}"
        );
    }
    let kept = ClockRead {
        word: 3,
        time_base: first + 100 * MS,
    };
    assert_eq!(hv.groups().partition().clock_read(), Some(kept));
}

use super::*;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

/// The kernel's `sc` for hypercall 232
/// [OFW-4.93 lv2_kernel a:0x8000000000022F74].
const KERNEL_GET_RTC_PC: u64 = 0x8000_0000_0002_2F74;

/// The last guest tick whose time base is in lv1's millisecond 99: the
/// time base 100 * 79,800 - 1, at 40 guest ticks a time-base tick.
const LAST_KEPT_TICK: u64 = (100 * 79_800) * 40 - 1;

fn request(tick: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: GET_RTC,
        inputs: [7; 8],
        pc: KERNEL_GET_RTC_PC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(tick),
    }
}

fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: GET_RTC,
        unit: r.unit,
        pc: r.pc,
        what,
    })
}

/// lv1's kept pair and the clock of its last read are zero
/// [OFW-4.93 lv1 a:0x373E28-0x373E3F], so a call in the first 100
/// milliseconds takes the kept path [OFW-4.93 lv1 a:0x2F7670-0x2F7684].
#[test]
fn a_call_in_lv1s_first_100_milliseconds_answers_0_in_r3_to_r10() {
    for tick in [0, 1, LAST_KEPT_TICK / 2, LAST_KEPT_TICK] {
        assert_eq!(
            get_rtc(&request(tick), Some("4.93")),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(0, [0; 7])),
            "tick {tick}"
        );
    }
}

#[test]
fn a_later_call_or_one_at_an_unread_firmware_is_refused() {
    for tick in [LAST_KEPT_TICK + 1, u64::MAX] {
        let r = request(tick);
        assert_eq!(
            get_rtc(&r, Some("4.93")),
            refused(
                &r,
                "a get_rtc that reads the system controller's clock, which CellGov does not model"
            ),
            "tick {tick}"
        );
    }
    // The firmware check comes first: a late call at an unread firmware
    // gets the firmware refusal.
    for firmware in [None, Some("4.92"), Some("")] {
        for tick in [0, LAST_KEPT_TICK + 1] {
            let r = request(tick);
            assert_eq!(
                get_rtc(&r, firmware),
                refused(&r, "a get_rtc at a firmware whose lv1 handler is not read"),
                "{firmware:?} tick {tick}"
            );
        }
    }
}

#[test]
fn the_hypervisor_answers_232_with_the_kept_pair() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    assert_eq!(
        hv.dispatch(&request(0)),
        HypercallDisposition::Answered(HypercallAnswer::lv1_status(0, [0; 7]))
    );
}

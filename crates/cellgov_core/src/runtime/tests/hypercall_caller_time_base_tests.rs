//! The runtime hands the hypervisor the run's time base, so a handler
//! that reads the time base never reads below a time base that the
//! caller read before its `sc`.

use cellgov_event::UnitId;
use cellgov_lv1::HypercallRefusal;
use cellgov_ps3_abi::lv1::call::GET_RTC;
use cellgov_ps3_abi::lv1::rtc::{lv1_milliseconds, GET_RTC_KEPT_MS};

use super::{runtime_with, step, PC};
use crate::runtime::types::StepError;

/// The last time base in lv1's millisecond 99, the last millisecond in
/// which `get_rtc` gives its kept pair.
const LAST_KEPT_TIME_BASE: u64 = 100 * 79_800 - 1;

#[test]
fn a_get_rtc_is_answered_to_the_callers_millisecond_99_and_refused_from_its_millisecond_100() {
    // The call's tick, 3, is in millisecond 0. lv1 compares its millisecond
    // clock with 99 [OFW-4.93 lv1 a:0x2F7670-0x2F7684]. A time base that the
    // caller read in millisecond 100 makes lv1 ask the system controller
    // [OFW-4.93 lv1 a:0x2F7688-0x2F77AC].
    assert_eq!(lv1_milliseconds(LAST_KEPT_TIME_BASE), GET_RTC_KEPT_MS);
    assert_eq!(
        lv1_milliseconds(LAST_KEPT_TIME_BASE + 1),
        GET_RTC_KEPT_MS + 1
    );
    let rows = [
        (None, true),
        (Some(LAST_KEPT_TIME_BASE), true),
        (Some(LAST_KEPT_TIME_BASE + 1), false),
    ];
    for (time_base, kept) in rows {
        let (mut rt, received) = runtime_with(GET_RTC, [0; 8], Some(0), time_base);
        rt.set_hypervisor_firmware("4.93");
        step(&mut rt).expect("the hypercall step");
        if kept {
            step(&mut rt).expect("the caller's next step");
            let writes = (4..=10).map(|reg| (reg, 0)).collect();
            assert_eq!(*received.borrow(), Some((Some(0), writes)), "{time_base:?}");
            assert_eq!(rt.hypervisor().refusal(), None, "{time_base:?}");
            continue;
        }
        assert_eq!(step(&mut rt), Err(StepError::HypercallRefused));
        assert_eq!(*received.borrow(), None);
        assert_eq!(
            rt.hypervisor().refusal(),
            Some(HypercallRefusal::UnmodelledInput {
                number: GET_RTC,
                unit: UnitId::new(0),
                pc: PC,
                what: "a get_rtc that reads the system controller's clock word, whose value at \
                       time base 0 no source gives",
            })
        );
    }
}

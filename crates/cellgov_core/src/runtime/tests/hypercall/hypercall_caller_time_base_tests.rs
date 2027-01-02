//! The runtime hands the hypervisor the run's time base, so a handler
//! that reads the time base never reads below a time base that the
//! caller read before its `sc`. A time base that `get_rtc` gives the
//! guest raises the run's time base, and never lowers it.

use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::ppu::CELL_PPU_TIMEBASE_HZ;
use cellgov_ps3_abi::lv1::call::GET_RTC;
use cellgov_ps3_abi::lv1::rtc::{lv1_milliseconds, GET_RTC_KEPT_MS};
use cellgov_time::{tb_to_ticks, GuestTicks};

use super::{runtime_with, step};

/// The last time base in lv1's millisecond 99, the last millisecond in
/// which `get_rtc` gives its kept pair.
const LAST_KEPT_TIME_BASE: u64 = 100 * 79_800 - 1;

#[test]
fn a_get_rtc_gives_the_kept_pair_to_millisecond_99_and_then_a_time_base_that_the_run_keeps() {
    // From millisecond 100, r5 is the time base that lv1 reads after the reply
    // of the system controller, and no later read of the time base is below it
    // [CBE-Handbook p:376 s:13.2.2].
    //
    // Facts: `lv1.partition.get_rtc.5`, `lv1.partition.get_rtc.7`,
    // `lv1.partition.get_rtc.8`, `lv1.partition.get_rtc.9`.
    assert_eq!(lv1_milliseconds(LAST_KEPT_TIME_BASE), GET_RTC_KEPT_MS);
    assert_eq!(
        lv1_milliseconds(LAST_KEPT_TIME_BASE + 1),
        GET_RTC_KEPT_MS + 1
    );
    let after_two_seconds = 2 * CELL_PPU_TIMEBASE_HZ + 5;
    // Columns: the time base at the start of the run, the time base that the
    // caller reads, then r4 and r5, and the time base that the run keeps.
    let rows = [
        (0, None, [0, 0], 0),
        (0, Some(LAST_KEPT_TIME_BASE), [0, 0], LAST_KEPT_TIME_BASE),
        (
            0,
            Some(LAST_KEPT_TIME_BASE + 1),
            [0, LAST_KEPT_TIME_BASE + 1],
            LAST_KEPT_TIME_BASE + 1,
        ),
        (
            0,
            Some(after_two_seconds),
            [2, after_two_seconds],
            after_two_seconds,
        ),
        (
            after_two_seconds,
            None,
            [2, after_two_seconds],
            after_two_seconds,
        ),
    ];
    for (start, read, [r4, r5], kept) in rows {
        let (mut rt, received) = runtime_with(GET_RTC, [0; 8], Some(0), read);
        rt.set_hypervisor_firmware("4.93");
        rt.time = GuestTicks::new(tb_to_ticks(start, 1));
        rt.registry.set_clock(UnitId::new(0), rt.time);
        step(&mut rt).expect("the hypercall step");
        assert_eq!(rt.time_base, kept, "start {start} read {read:?}");
        step(&mut rt).expect("the caller's next step");
        let writes = (4..=10).zip([r4, r5, 0, 0, 0, 0, 0]).collect();
        let received = received.borrow().clone();
        assert_eq!(
            received,
            Some((Some(0), writes)),
            "start {start} read {read:?}"
        );
        assert_eq!(rt.hypervisor().refusal(), None, "start {start}");
        // Another caller reads a time base after the last clock read. The run
        // keeps that later value through its hypercall
        // [CBE-Handbook p:376 s:13.2.2].
        let later = kept + 1000;
        rt.register_unit_with(move |id| super::Caller {
            id,
            args: [GET_RTC; 9],
            thread: Some(1),
            time_base: Some(later),
            steps: 0,
            received: Default::default(),
        });
        step(&mut rt).expect("the second hypercall step");
        assert_eq!(rt.time_base, later, "start {start} read {read:?}");
    }
}

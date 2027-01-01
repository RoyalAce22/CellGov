use super::*;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::dabr::{DABRX_BTI, DABRX_HYP, DABRX_PNH, DABRX_PRO};
use cellgov_time::GuestTicks;

/// The kernel's first `sc` for hypercall 96
/// [OFW-4.93 lv2_kernel a:0x8000000000276198].
const KERNEL_SET_DABR_PC: u64 = 0x8000_0000_0027_6198;

/// A DABR value with an address and DW and DR set.
const DABR: u64 = 0x0000_0000_1000_0103;

fn request(thread: Option<u8>, dabr: u64, dabrx: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: SET_DABR,
        inputs: [dabr, dabrx, 7, 7, 7, 7, 7, 7],
        pc: KERNEL_SET_DABR_PC,
        lr: 0,
        thread,
        problem_state: false,
        tick: GuestTicks::new(5),
        time_base: 0,
    }
}

fn set_answer(thread: u8, dabr: u64, dabrx: u64) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    answer.push_change(PartitionChange::DabrSet(DabrSetting {
        thread,
        dabr,
        dabrx,
    }));
    HypercallDisposition::Answered(answer)
}

fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: SET_DABR,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(what),
    })
}

#[test]
fn an_accepted_dabrx_sets_the_callers_values_and_answers_r3_0() {
    // lv1 does not check r3 [OFW-4.93 lv1 a:0x2EB550-0x2EB568], and accepts
    // each DABRX of BTI, PNH and PRO with a PRIVM bit.
    let dabrxes = [
        DABRX_PRO,
        DABRX_PNH,
        DABRX_PNH | DABRX_PRO,
        DABRX_BTI | DABRX_PRO,
        DABRX_BTI | DABRX_PNH,
        DABRX_BTI | DABRX_PNH | DABRX_PRO,
    ];
    for thread in 0..2u8 {
        for dabr in [0, DABR, u64::MAX] {
            for dabrx in dabrxes {
                assert_eq!(
                    set_dabr(&request(Some(thread), dabr, dabrx), Some("4.93")),
                    set_answer(thread, dabr, dabrx),
                    "thread {thread}, dabr {dabr:#x}, dabrx {dabrx:#x}"
                );
            }
        }
    }
}

/// [OFW-4.93 lv1 a:0x2EB550-0x2EB568]: the handler returns the failed
/// check's r3 and does not call the set routine.
#[test]
fn a_dabrx_that_fails_a_check_answers_the_r4_marked_status_with_no_change() {
    for dabrx in [
        0,
        DABRX_BTI,
        DABRX_HYP,
        DABRX_HYP | DABRX_PRO,
        DABRX_HYP | DABRX_PNH | DABRX_PRO,
        0x10 | DABRX_PRO,
        1 << 63 | DABRX_PRO,
    ] {
        assert_eq!(
            set_dabr(&request(Some(0), DABR, dabrx), Some("4.93")),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(SET_DABR_DABRX_R3, [0; 7])),
            "dabrx {dabrx:#x}"
        );
    }
}

#[test]
fn a_call_at_an_unread_firmware_or_from_no_thread_is_refused() {
    for firmware in [None, Some("4.92"), Some("")] {
        let r = request(Some(0), DABR, DABRX_PRO);
        assert_eq!(
            set_dabr(&r, firmware),
            refused(&r, "a set_dabr at a firmware whose lv1 handler is not read"),
            "{firmware:?}"
        );
    }
    let r = request(None, DABR, DABRX_PRO);
    assert_eq!(
        set_dabr(&r, Some("4.93")),
        refused(&r, "a set_dabr from a unit that names no hardware thread")
    );
}

#[test]
fn a_failed_check_from_no_thread_answers_the_status() {
    // The handler checks r4 before it gives the calling thread's context to
    // the set routine [OFW-4.93 lv1 a:0x2EB550-0x2EB56C].
    assert_eq!(
        set_dabr(&request(None, DABR, 0), Some("4.93")),
        HypercallDisposition::Answered(HypercallAnswer::lv1_status(SET_DABR_DABRX_R3, [0; 7]))
    );
}

#[test]
fn the_hypervisor_keeps_the_last_values_of_each_thread() {
    // Each thread has its own DABR [CBE-Handbook p:250 s:9.5.3.1]: a call
    // replaces its caller's values and leaves the other thread's.
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    for (thread, dabr) in [(0, DABR), (1, 0), (0, 0x2000_0003)] {
        assert!(matches!(
            hv.dispatch(&request(Some(thread), dabr, DABRX_PRO)),
            HypercallDisposition::Answered(_)
        ));
    }
    assert!(matches!(
        hv.dispatch(&request(Some(1), DABR, DABRX_HYP)),
        HypercallDisposition::Answered(_)
    ));
    let dabrs = hv.groups().partition().dabrs();
    assert_eq!(
        [dabrs.thread(0), dabrs.thread(1), dabrs.thread(2)],
        [
            Some(DabrSetting {
                thread: 0,
                dabr: 0x2000_0003,
                dabrx: DABRX_PRO
            }),
            Some(DabrSetting {
                thread: 1,
                dabr: 0,
                dabrx: DABRX_PRO
            }),
            None,
        ]
    );
}

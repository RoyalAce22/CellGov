//! The DEC = 0 write of the return to the caller of a hypercall.

use cellgov_ps3_abi::lv1::call::{GET_LOGICAL_PPE_ID, PAUSE};
use cellgov_ps3_abi::lv1::table::HYPERCALL_TABLE_ENTRIES;
use cellgov_time::GuestTicks;

use super::{answered, booted, call, msrs, storage, KERNEL_MSR};
use crate::{CallerTranslation, Compare, HypercallRequest, RunningThread, RunningThreads};

/// The registers of thread 1, whose decrementer reads `decrementer`.
pub(super) fn running(decrementer: u32) -> RunningThreads {
    RunningThreads([
        None,
        Some(RunningThread {
            pc: 0x8000_0000_0000_1000,
            msr: KERNEL_MSR,
            decrementer,
            time_base: 0x100,
            tick: GuestTicks::ZERO,
        }),
    ])
}

#[test]
fn the_return_to_the_caller_writes_dec_0_only_for_a_negative_decrementer_and_an_open_window() {
    // lv1's handler takes the decrementer interrupt, whose entry sets the byte
    // at +1830 [OFW-4.93 lv1 a:0x2C632C-0x2C6374]. The return writes DEC = 0
    // for it, and its compare of the byte with 0 leaves GT in CR0
    // [OFW-4.93 lv1 a:0x102C-0x1050] [OFW-4.93 lv1 a:0x1094-0x109C].
    // The pause step ends with no pause for the byte only in mode 0
    // [OFW-4.93 lv1 a:0x2C6924-0x2C692C].
    // A problem-state call and a number that lv1 has no handler for run no
    // handler.
    let ppe_id = call(GET_LOGICAL_PPE_ID, &[], 1);
    let problem_state = HypercallRequest {
        problem_state: true,
        ..ppe_id
    };
    let unhandled = call(14, &[], 1);
    let past_the_table = call(HYPERCALL_TABLE_ENTRIES, &[], 1);
    let gt = Some(Compare::Greater);
    let eq = Some(Compare::Equal);
    // The call, the decrementer, whether the caller pauses, whether the
    // return writes DEC = 0, and the CR0 of the return.
    let rows = [
        ("ppe id", ppe_id, 0x8000_0000, false, true, gt),
        ("ppe id", ppe_id, 0xFFFF_FFFF, false, true, gt),
        ("ppe id", ppe_id, 0, false, false, eq),
        ("ppe id", ppe_id, 0x7FFF_FFFF, false, false, eq),
        ("mode 0", call(PAUSE, &[0], 1), 0x8000_0000, false, true, gt),
        ("mode 0", call(PAUSE, &[0], 1), 0, true, false, eq),
        ("mode 1", call(PAUSE, &[1], 1), 0x8000_0000, true, false, eq),
        ("mode 2", call(PAUSE, &[2], 1), 0x8000_0000, false, true, gt),
        (
            "problem state",
            problem_state,
            0x8000_0000,
            false,
            false,
            eq,
        ),
        ("no handler", unhandled, 0x8000_0000, false, false, eq),
        (
            "past the table",
            past_the_table,
            0x8000_0000,
            false,
            false,
            eq,
        ),
    ];
    for (name, request, decrementer, pauses, clears, cr0) in rows {
        let row = format!("{name}, decrementer {decrementer:#x}");
        let storage = storage(0);
        let mut hv = booted(&storage);
        let answer = answered(hv.dispatch_signalling(
            &request,
            CallerTranslation::Loads,
            &storage,
            &msrs(None, Some(KERNEL_MSR)),
            &running(decrementer),
        ));
        assert_eq!(
            (answer.pauses_caller, answer.clears_decrementer),
            (pauses, clears),
            "{row}"
        );
        let returned = answer.return_registers(&request, Some("4.93"));
        assert_eq!(returned.cr[0], cr0, "{row}");
    }
}

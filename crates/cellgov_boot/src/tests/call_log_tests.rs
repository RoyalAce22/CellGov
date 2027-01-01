//! The stream, the level and the text of each message about a call.

use cellgov_diag::{Gap, System};
use cellgov_mem::{GuestMemory, ProvisionalRead};
use cellgov_ps3_abi::lv1::call::GET_LOGICAL_PARTITION_ID;
use cellgov_ps3_abi::lv2::syscall::{PROCESS_EXIT, TIMER_CREATE, TTY_WRITE, UNRESOLVED_IMPORT};
use cellgov_time::Budget;

use super::*;

const TIMER: Gap = Gap::not_modelled(System::Lv2, "a timer object");
const REGISTERS: Gap = Gap::not_modelled(System::Lv1, "the registers").needs("a capture");

const LV2_CALL: CallRecord = CallRecord {
    number: CallNumber::System(TIMER_CREATE),
    unit: UnitId::new(3),
    thread: None,
    problem_state: false,
    step: 7,
    args: [0x100, 0, 0, 0, 0, 0, 0, 0xFF],
    pc: Some(0x1_0000),
    outcome: Outcome::Handled,
    first_at_site: false,
    result: Some(0),
};

/// A write of 4 bytes to channel 0.
const WRITE: CallRecord = CallRecord {
    number: CallNumber::System(TTY_WRITE),
    args: [0, 0x100, 4, 0x200, 0, 0, 0, 0],
    ..LV2_CALL
};

/// [`WRITE`] with a channel above 32 bits.
const WIDE_WRITE: CallRecord = CallRecord {
    args: [1 << 32, 0x100, 4, 0x200, 0, 0, 0, 0],
    ..WRITE
};

const HYPERCALL: CallRecord = CallRecord {
    number: CallNumber::Hypercall(GET_LOGICAL_PARTITION_ID),
    thread: Some(1),
    ..LV2_CALL
};

fn text(event: &Event) -> String {
    cellgov_log::message(event)
}

#[test]
fn the_level_follows_the_outcome_and_only_the_first_call_of_a_site_is_a_warning() {
    use Outcome::{Handled, Missing, Stubbed};
    let cases = [
        (LV2_CALL, Handled, false, Stream::LogOnly, Level::Debug),
        (
            LV2_CALL,
            Stubbed(TIMER),
            true,
            Stream::Warnings,
            Level::Warn,
        ),
        (
            LV2_CALL,
            Stubbed(TIMER),
            false,
            Stream::LogOnly,
            Level::Debug,
        ),
        (
            LV2_CALL,
            Missing(TIMER),
            true,
            Stream::Warnings,
            Level::Error,
        ),
        (
            LV2_CALL,
            Missing(TIMER),
            false,
            Stream::LogOnly,
            Level::Debug,
        ),
        // The warning about the dropped text comes from another place.
        (
            WRITE,
            Stubbed(UNREADABLE_TTY_TEXT),
            true,
            Stream::LogOnly,
            Level::Debug,
        ),
        // Another part of a write has its own warning.
        (WRITE, Stubbed(TIMER), true, Stream::Warnings, Level::Warn),
        (
            WIDE_WRITE,
            Stubbed(TIMER),
            true,
            Stream::Warnings,
            Level::Warn,
        ),
        (HYPERCALL, Handled, false, Stream::LogOnly, Level::Debug),
        (
            HYPERCALL,
            Stubbed(REGISTERS),
            true,
            Stream::Warnings,
            Level::Warn,
        ),
        (
            HYPERCALL,
            Stubbed(REGISTERS),
            false,
            Stream::LogOnly,
            Level::Debug,
        ),
        (
            HYPERCALL,
            Missing(REGISTERS),
            true,
            Stream::LogOnly,
            Level::Fatal,
        ),
    ];
    for (call, outcome, first_at_site, stream, level) in cases {
        let call = CallRecord {
            outcome,
            first_at_site,
            ..call
        };
        let (shown_on, shown_at, ..) = made(&call);
        assert_eq!((shown_on, shown_at), (stream, level), "{call:?}");
    }
}

#[test]
fn a_message_names_the_call_its_end_and_its_place() {
    let stubbed = CallRecord {
        outcome: Outcome::Stubbed(TIMER),
        ..LV2_CALL
    };
    let blocked = CallRecord {
        result: None,
        ..LV2_CALL
    };
    let exit = CallRecord {
        number: CallNumber::System(PROCESS_EXIT),
        ..blocked
    };
    let import = CallRecord {
        number: CallNumber::System(UNRESOLVED_IMPORT),
        ..LV2_CALL
    };
    let refused = CallRecord {
        outcome: Outcome::Missing(REGISTERS),
        result: None,
        ..HYPERCALL
    };
    let cases = [
        (
            LV2_CALL,
            "lv2: sys_timer_create (70) returned CELL_OK (0x0): \
             args 0x100 0x0 0x0 0x0 0x0 0x0 0x0 0xff, pc 0x10000, unit 3",
        ),
        (
            stubbed,
            "lv2: Not modelled: a timer object: sys_timer_create (70) returned CELL_OK (0x0): \
             args 0x100 0x0 0x0 0x0 0x0 0x0 0x0 0xff, pc 0x10000, unit 3",
        ),
        (
            blocked,
            "lv2: sys_timer_create (70) did not return yet, from step 7: \
             args 0x100 0x0 0x0 0x0 0x0 0x0 0x0 0xff, pc 0x10000, unit 3",
        ),
        (
            exit,
            "lv2: sys_process_exit (22) did not return: \
             args 0x100 0x0 0x0 0x0 0x0 0x0 0x0 0xff, pc 0x10000, unit 3",
        ),
        (
            import,
            "lv2: import stub (65536) returned CELL_OK (0x0): \
             args 0x100 0x0 0x0 0x0 0x0 0x0 0x0 0xff, pc 0x10000, unit 3",
        ),
        (
            HYPERCALL,
            "lv1: get_logical_partition_id (74) returned 0x0: \
             args 0x100 0x0 0x0 0x0 0x0 0x0 0x0 0xff, pc 0x10000, thread 1",
        ),
        (
            refused,
            "lv1: Not modelled: the registers (needs: a capture): \
             get_logical_partition_id (74) did not return: \
             args 0x100 0x0 0x0 0x0 0x0 0x0 0x0 0xff, pc 0x10000, thread 1",
        ),
    ];
    for (call, expected) in cases {
        let (_, _, at, event) = made(&call);
        assert_eq!(text(&event), expected);
        assert_eq!((at.step, at.pc), (7, Some(0x1_0000)));
        assert_eq!(at.thread, Some(thread_of(call.unit, call.thread)));
    }
}

#[test]
fn a_late_return_and_a_reserved_read_have_a_message_of_their_own() {
    let rt = Runtime::new(GuestMemory::new(16), Budget::new(1), 1);
    let end = CallReturn {
        number: CallNumber::System(TIMER_CREATE),
        unit: UnitId::new(3),
        pc: Some(0x1_0000),
        made_at: 7,
        result: 0xFFFF_FFFF_8001_0005,
    };
    let (stream, level, at, event) = returned(&rt, &end);
    assert_eq!((stream, level), (Stream::LogOnly, Level::Debug));
    let caller = Some(Thread::Unit(UnitId::new(3)));
    assert_eq!((at.thread, at.pc), (caller, Some(0x1_0000)));
    assert_eq!(
        text(&event),
        "lv2: sys_timer_create (70) returned CELL_ESRCH (0x80010005): \
         pc 0x10000, unit 3, from step 7"
    );

    for (first, expected) in [
        (true, (Stream::Warnings, Level::Warn)),
        (false, (Stream::LogOnly, Level::Debug)),
    ] {
        let read = ReservedRead {
            unit: UnitId::new(3),
            step: 9,
            read: ProvisionalRead {
                addr: 0xC000_0000,
                len: 4,
                hits: 2,
            },
            gap: Gap::not_modelled(System::Gpu, "the memory"),
            first,
        };
        let (stream, level, at, event) = reserved_read(&read);
        assert_eq!((stream, level, at.step), (expected.0, expected.1, 9));
        assert_eq!(
            text(&event),
            "gpu: Not modelled: the memory: read 0x0 from 0xc0000000: 4 bytes, 2x, unit 3"
        );
    }
}

#[path = "call_log_break_tests.rs"]
mod breaks;

#[test]
fn a_row_of_the_summary_counts_the_calls_of_a_site() {
    let site = GapSite {
        gap: TIMER,
        number: Some(CallNumber::System(TIMER_CREATE)),
        pc: Some(0x1_0000),
    };
    assert_eq!(
        text(&gap_row(&site, 12)),
        "        12x  lv2: Not modelled: a timer object: sys_timer_create (70), pc 0x10000"
    );
    let read = GapSite {
        number: None,
        pc: None,
        ..site
    };
    assert_eq!(
        text(&gap_row(&read, 3)),
        "         3x  lv2: Not modelled: a timer object: read"
    );
}

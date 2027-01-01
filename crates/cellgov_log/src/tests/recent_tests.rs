use super::*;

use cellgov_ps3_abi::lv2::syscall::{PROCESS_EXIT, TIMER_USLEEP};

/// The call in the step `step`, which has the step as its first argument.
fn call(thread: u8, step: u64) -> RecentCall {
    RecentCall {
        number: CallNumber::System(TIMER_USLEEP),
        thread: Thread::Hardware(thread),
        step,
        pc: Some(0x100),
        args: [step, 0, 0, 0, 0, 0, 0, 0],
    }
}

fn line(thread: u8, step: u64, end: &str) -> String {
    format!(
        "  lv2: sys_timer_usleep (141){end}: args 0x{step:x} 0x0 0x0 0x0 0x0 0x0 0x0 0x0, \
         pc 0x100, thread {thread}, step {step}"
    )
}

const RETURNED: Option<CallEnd> = Some(CallEnd::Returned(0));

#[test]
fn a_history_past_its_size_keeps_the_newest_entries_and_each_open_call() {
    let recent = RecentCalls::default();
    recent.made(call(1, 1), None);
    let last = 2 * RECENT_CALLS as u64 + 10;
    for step in 2..=last {
        recent.made(call(0, step), RETURNED);
        recent.at_pc(Thread::Hardware(0), step, step);
    }
    let mut expected = vec!["recent calls:".to_owned()];
    let first = last + 1 - RECENT_CALLS as u64;
    expected.extend((first..=last).map(|step| line(0, step, " returned CELL_OK (0x0)")));
    expected.push("no return seen:".to_owned());
    expected.push(line(1, 1, ""));
    expected.push("recent pcs:".to_owned());
    let pcs: Vec<u64> = (last + 1 - RECENT_PCS as u64..=last).collect();
    expected.extend(pcs.chunks(PCS_IN_A_LINE).map(|pcs| {
        let pcs: Vec<String> = pcs.iter().map(|pc| format!("0x{pc:x}")).collect();
        format!("  thread 0: {}", pcs.join(" "))
    }));
    assert_eq!(recent.text(), Some(expected.join("\n")));
}

#[test]
fn a_call_leaves_the_open_ones_with_its_end_and_no_other_call_does() {
    let recent = RecentCalls::default();
    for (thread, step) in [(0, 1), (1, 2), (0, 3), (1, 4)] {
        recent.made(call(thread, step), None);
    }
    // No call has this thread and this step.
    recent.end(Thread::Hardware(0), 2, CallEnd::Returned(1), 5);
    recent.end(Thread::Hardware(1), 2, CallEnd::Returned(0x8001_0002), 6);
    recent.end(Thread::Hardware(0), 1, CallEnd::Missed, 7);
    recent.end(Thread::Hardware(0), 3, CallEnd::Unclear, 8);
    let exit = RecentCall {
        number: CallNumber::System(PROCESS_EXIT),
        ..call(0, 9)
    };
    recent.made(exit, Some(CallEnd::NoReturn));
    let expected = [
        "recent calls:".to_owned(),
        line(1, 2, " returned 0x80010002") + " to 6",
        line(0, 1, " return missed") + " to 7",
        line(0, 3, " return unclear") + " to 8",
        line(0, 9, " did not return").replace("sys_timer_usleep (141)", "sys_process_exit (22)"),
        "no return seen:".to_owned(),
        line(1, 4, ""),
    ];
    assert_eq!(recent.text(), Some(expected.join("\n")));
}

#[test]
fn an_error_has_the_calls_since_the_last_error_and_a_fatal_record_has_all_of_them() {
    let recent = RecentCalls::default();
    assert_eq!(recent.for_record(Level::Fatal), None, "no step");
    recent.made(call(1, 1), None);
    recent.made(call(0, 2), RETURNED);
    let open = format!("no return seen:\n{}", line(1, 1, ""));
    let made = |step| line(0, step, " returned CELL_OK (0x0)");
    for level in [Level::Warn, Level::Info, Level::Debug, Level::Trace] {
        assert_eq!(recent.for_record(level), None, "{level:?}");
    }
    let first = format!("recent calls:\n{}\n{open}", made(2));
    assert_eq!(recent.for_record(Level::Error), Some(first));
    assert_eq!(
        recent.for_record(Level::Error).as_deref(),
        Some("recent calls: as above")
    );
    recent.at_pc(Thread::Hardware(0), 0x200, 3);
    let pc = "recent pcs:\n  thread 0: 0x200";
    let no_call = format!("recent calls since step 2: none\n{open}\n{pc}");
    assert_eq!(recent.for_record(Level::Error), Some(no_call));
    recent.made(call(0, 4), RETURNED);
    let second = format!("recent calls since step 3:\n{}\n{open}", made(4));
    assert_eq!(recent.for_record(Level::Error), Some(second));

    let whole = format!("recent calls:\n{}\n{}\n{open}\n{pc}", made(2), made(4));
    assert_eq!(recent.for_record(Level::Fatal).as_ref(), Some(&whole));
    for level in [Level::Fatal, Level::Error] {
        let again = recent.for_record(level);
        assert_eq!(again.as_deref(), Some("recent calls: as above"));
    }
    assert_eq!(recent.text(), Some(whole), "a reader changes nothing");

    recent.made(call(0, 5), RETURNED);
    let calls = [made(2), made(4), made(5)].join("\n");
    let whole = format!("recent calls:\n{calls}\n{open}\n{pc}");
    assert_eq!(recent.for_record(Level::Fatal), Some(whole));

    // The call opens in the step of the last error.
    recent.made(call(2, 5), None);
    let open = format!("{open}\n{}", line(2, 5, ""));
    let opened = format!("recent calls since step 5: none\n{open}");
    assert_eq!(recent.for_record(Level::Error), Some(opened));

    // One call more than the list has room for, and the first of them is gone.
    let size = RECENT_CALLS as u64;
    for (from, count, first, since) in [
        (6, size, 6, " since step 5"),
        (6 + size, size + 1, 7 + size, ""),
    ] {
        let steps = from..from + count;
        for step in steps.clone() {
            recent.made(call(0, step), RETURNED);
        }
        let calls: Vec<String> = (first..steps.end).map(made).collect();
        let expected = format!("recent calls{since}:\n{}\n{open}", calls.join("\n"));
        assert_eq!(recent.for_record(Level::Error), Some(expected), "{count}");
    }

    // The runtime answers the call of step 499 in step 500.
    recent.at_pc(Thread::Hardware(0), 0x200, 500);
    recent.made(call(0, 499), RETURNED);
    assert!(recent.for_record(Level::Error).is_some());
    recent.made(call(0, 501), RETURNED);
    let expected = format!("recent calls since step 500:\n{}\n{open}", made(501));
    assert_eq!(recent.for_record(Level::Error), Some(expected));
}

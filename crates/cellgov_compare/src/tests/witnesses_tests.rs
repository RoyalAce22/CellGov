use std::collections::BTreeMap;

use crate::boot_history::{parse, render_line, BootHistoryEntry};
use crate::identity::RunIdentity;
use crate::witness_parse::{
    diagnostic_lines, known_witness_names, line_of, parse_witness_lines, tracked_line_prefixes,
    ParsedWitnesses,
};
use crate::witnesses::{
    check_all, record, unrecorded, Witness, WitnessClass, WitnessFailure, WitnessSet,
};

fn obs(pairs: &[(&str, u64)]) -> BTreeMap<String, u64> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), *v)).collect()
}

/// Observation whose `seen_lines` covers every named witness, so the
/// class checks are exercised rather than the line-absence arm.
fn parsed(pairs: &[(&str, u64)]) -> ParsedWitnesses {
    ParsedWitnesses {
        values: obs(pairs),
        unsupported_syscalls: BTreeMap::new(),
        seen_lines: pairs.iter().filter_map(|(k, _)| line_of(k)).collect(),
    }
}

fn baseline(pairs: &[(&str, u64, WitnessClass)]) -> WitnessSet {
    pairs
        .iter()
        .map(|(k, v, c)| {
            (
                (*k).to_string(),
                Witness {
                    value: *v,
                    class: *c,
                },
            )
        })
        .collect()
}

#[test]
fn exact_rejects_any_movement() {
    let b = baseline(&[("host_invariant_breaks", 43, WitnessClass::Exact)]);
    assert!(check_all(&b, &parsed(&[("host_invariant_breaks", 43)])).is_empty());
    assert_eq!(
        check_all(&b, &parsed(&[("host_invariant_breaks", 44)])).len(),
        1
    );
    assert_eq!(
        check_all(&b, &parsed(&[("host_invariant_breaks", 42)])).len(),
        1
    );
}

#[test]
fn at_least_tolerates_growth_and_rejects_loss() {
    let b = baseline(&[("ldarx", 100, WitnessClass::AtLeast)]);
    assert!(check_all(&b, &parsed(&[("ldarx", 100)])).is_empty());
    assert!(check_all(&b, &parsed(&[("ldarx", 5000)])).is_empty());
    assert_eq!(check_all(&b, &parsed(&[("ldarx", 99)])).len(), 1);
}

#[test]
fn absent_rejects_a_path_that_started_firing() {
    let b = baseline(&[("dcbz", 0, WitnessClass::Absent)]);
    assert!(check_all(&b, &parsed(&[("dcbz", 0)])).is_empty());
    assert_eq!(check_all(&b, &parsed(&[("dcbz", 1)])).len(), 1);
}

#[test]
fn informational_never_fails() {
    let b = baseline(&[("dcbz", 100, WitnessClass::Informational)]);
    assert!(check_all(&b, &parsed(&[("dcbz", 999_999)])).is_empty());
    assert!(check_all(&b, &parsed(&[("dcbz", 0)])).is_empty());
}

#[test]
fn a_recorded_witness_that_vanishes_is_a_line_absence_failure() {
    let b = baseline(&[("ldarx", 100, WitnessClass::AtLeast)]);
    let failures = check_all(&b, &parsed(&[]));
    assert_eq!(failures.len(), 1);
    assert!(matches!(&failures[0], WitnessFailure::LineAbsent { .. }));
}

#[test]
fn an_absent_class_witness_fails_when_its_line_is_never_emitted() {
    let b = baseline(&[("dcbz", 0, WitnessClass::Absent)]);
    assert!(
        check_all(&b, &parsed(&[("dcbz", 0)])).is_empty(),
        "line emitted, value 0: passes"
    );
    let failures = check_all(&b, &parsed(&[]));
    assert_eq!(failures.len(), 1, "line never emitted: fails");
    assert!(matches!(&failures[0], WitnessFailure::LineAbsent { .. }));
}

#[test]
fn a_baseline_witness_unknown_to_this_build_fails() {
    let b = baseline(&[("renamed_away", 3, WitnessClass::AtLeast)]);
    let failures = check_all(&b, &parsed(&[]));
    assert_eq!(failures.len(), 1);
    assert!(matches!(
        &failures[0],
        WitnessFailure::UnknownWitness { .. }
    ));
}

#[test]
fn parse_witness_lines_refuses_each_malformed_line() {
    // Each row is a case name, a stderr, and a substring of its one error.
    let cases = [
        (
            "duplicate line, not last-write-wins",
            "BENCH_DCBZ_WITNESS: count=1\nBENCH_DCBZ_WITNESS: count=2\n",
            "more than once",
        ),
        (
            "unknown key on a tracked line, not a dropped witness",
            "BENCH_PRX_LOAD_WITNESS: hle_stubs=1 missing=2\n",
            "missing",
        ),
        // The old parser read a malformed value as zero, which is
        // indistinguishable from a boot that never reached the path.
        (
            "malformed value, not a zero",
            "BENCH_DCBZ_WITNESS: count=banana",
            "banana",
        ),
    ];
    let mismatches: Vec<String> = cases
        .iter()
        .filter_map(|(name, stderr, want)| match parse_witness_lines(stderr) {
            Err(errs) if errs.len() == 1 && errs[0].to_string().contains(want) => None,
            got => Some(format!(
                "case {name}: {stderr:?}: expected one error containing {want:?}, got {got:?}"
            )),
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "{} of {} rows failed:\n{}",
        mismatches.len(),
        cases.len(),
        mismatches.join("\n")
    );
}

#[test]
fn unrecorded_names_witnesses_the_baseline_lacks() {
    let b = baseline(&[("ldarx", 1, WitnessClass::AtLeast)]);
    assert_eq!(
        unrecorded(&b, &obs(&[("ldarx", 1), ("brand_new", 7)])),
        vec!["brand_new"]
    );
    assert!(unrecorded(&b, &obs(&[("ldarx", 1)])).is_empty());
}

#[test]
fn first_record_classifies_by_observed_value() {
    let r = record(
        None,
        &obs(&[("ldarx", 5), ("dcbz", 0), ("host_invariant_breaks", 3)]),
    );
    assert_eq!(r["ldarx"].class, WitnessClass::AtLeast);
    assert_eq!(r["dcbz"].class, WitnessClass::Absent);
    assert_eq!(r["host_invariant_breaks"].class, WitnessClass::Exact);
}

#[test]
fn both_uart_command_inventories_are_exact_frontier_rows() {
    // Both directions are findings: a new command id reached, and a
    // command id newly answered.
    for name in ["uart_cids_distinct", "uart_unknown_cids"] {
        assert!(WitnessClass::is_exact_by_default(name), "{name}");
        assert_eq!(
            WitnessClass::classify_on_record(name, 3),
            WitnessClass::Exact
        );
        assert_eq!(
            WitnessClass::classify_on_record(name, 0),
            WitnessClass::Exact
        );
        assert!(WitnessClass::Exact.check(name, 3, 2).is_err());
        assert!(WitnessClass::Exact.check(name, 3, 4).is_err());
    }
    // A baseline already holding the row Absent keeps it at 0 and
    // reclassifies to Exact once it fires.
    let prev = baseline(&[("uart_unknown_cids", 0, WitnessClass::Absent)]);
    assert_eq!(
        record(Some(&prev), &obs(&[("uart_unknown_cids", 0)]))["uart_unknown_cids"].class,
        WitnessClass::Absent
    );
    assert_eq!(
        record(Some(&prev), &obs(&[("uart_unknown_cids", 2)]))["uart_unknown_cids"].class,
        WitnessClass::Exact
    );
    for name in [
        "uart_events_gated",
        "uart_rx_overflow_bytes",
        "uart_readers_queued",
    ] {
        assert!(
            !WitnessClass::is_exact_by_default(name),
            "{name} is a plain counter"
        );
    }
}

#[test]
fn re_record_preserves_a_promoted_class() {
    let promoted = baseline(&[("ldarx", 5, WitnessClass::Exact)]);
    let r = record(Some(&promoted), &obs(&[("ldarx", 9)]));
    assert_eq!(r["ldarx"].value, 9);
    assert_eq!(r["ldarx"].class, WitnessClass::Exact);
}

#[test]
fn re_record_reclassifies_absent_that_started_firing() {
    let prev = baseline(&[("dcbz", 0, WitnessClass::Absent)]);
    let r = record(Some(&prev), &obs(&[("dcbz", 3)]));
    assert_eq!(r["dcbz"].value, 3);
    assert_eq!(r["dcbz"].class, WitnessClass::AtLeast);
    // Still-zero stays Absent.
    let r = record(Some(&prev), &obs(&[("dcbz", 0)]));
    assert_eq!(r["dcbz"].class, WitnessClass::Absent);
}

#[test]
fn parses_every_bench_line_shape() {
    let stderr = "\
BENCH_VRSAVE_WITNESS: mfvrsave_executed=4 vrsave_written=true
BENCH_HOST_INVARIANT_BREAKS_WITNESS: count=43
BENCH_ATOMIC_WITNESS: ldarx=1 stdcx=2 lwarx=3 stwcx=4
BENCH_MEM_FAULT_WITNESS: arm_entries=5 unmapped_routed=6
BENCH_TIMER_SLEEP_WITNESS: count=18
BENCH_RSX_LABEL_WRITES_WITNESS: count=7
BENCH_RSX_SET_REFERENCE_WITNESS: count=8
BENCH_DCBZ_WITNESS: count=9
BENCH_SPU_IMAGE_REGISTER_WITNESS: count=10
BENCH_SPU_THREAD_INIT_WITNESS: count=11
BENCH_LWMUTEX_COND_WITNESS: lwmutex_acquires=12 lwmutex_releases=13 cond_reacquires=14
BENCH_AUTHORITY_ID_WITNESS: program_authority_id=0x1010000001000003 lwmutex_unknown_locks=15
BENCH_MUTEX_UNLOCK_WITNESS: not_owner=19
BENCH_REGISTER_MODULE_WITNESS: calls=20 manual=21 linked_slots=22 unresolved_nids=23
BENCH_EVENT_PORT_WITNESS: ipc_connect_attempts=24 ipc_connect_bound=25 keyed_queues=26
BENCH_UNSUPPORTED_SYSCALL_WITNESS: distinct=2 12=3 900=1
BENCH_SYSTEM_IPC_WITNESS: shm_creates=27 shm_attaches=28 shm_maps=29 shm_writes=30 cond_creates=31 cond_waits=32 cond_signals=33 event_queue_creates=34 event_queue_references=35 event_queue_enqueues=36 event_port_connects=37 distinct_keys=38
BENCH_PRX_LOAD_WITNESS: hle_stubs=16 not_found=17
BENCH_UART_WITNESS: distinct=39 unknown=40 events_gated=41 rx_overflow_bytes=42 readers_queued=44
";
    let w = parse_witness_lines(stderr).expect("all lines are well formed");
    assert_eq!(w.values["mfvrsave_executed"], 4);
    assert_eq!(w.values["vrsave_written"], 1, "booleans record as 0 or 1");
    assert_eq!(w.values["host_invariant_breaks"], 43);
    assert_eq!(w.values["timer_sleeps"], 18);
    assert_eq!(w.values["stwcx"], 4);
    assert_eq!(w.values["mem_fault_unmapped_routed"], 6);
    assert_eq!(w.values["lwmutex_unknown_locks"], 15);
    assert_eq!(w.values["prx_load_hle_stubs"], 16);
    assert_eq!(w.values["prx_load_not_found"], 17);
    assert_eq!(w.values["mutex_unlock_not_owner"], 19);
    assert_eq!(w.values["register_module_unresolved_nids"], 23);
    assert_eq!(w.values["event_port_keyed_queues"], 26);
    assert_eq!(w.values["unsupported_syscalls_distinct"], 2);
    assert_eq!(w.values["system_ipc_event_port_connects"], 37);
    assert_eq!(w.values["system_ipc_distinct_keys"], 38);
    assert_eq!(w.values["uart_cids_distinct"], 39);
    assert_eq!(w.values["uart_rx_overflow_bytes"], 42);
    assert_eq!(w.values["uart_readers_queued"], 44);
    assert_eq!(
        w.values.len(),
        known_witness_names().len(),
        "every known witness parsed from the full line set"
    );
    assert_eq!(
        w.seen_lines.len(),
        19,
        "every emitted line is remembered for the presence check"
    );
    assert!(
        !w.values.contains_key("program_authority_id"),
        "ignored fields on a tracked line are skipped, not recorded"
    );
    assert!(
        !w.values.contains_key("12") && !w.values.contains_key("900"),
        "the per-syscall inventory tail is admitted, not recorded"
    );
}

#[test]
fn the_unsupported_syscall_tail_admits_integer_keys_only() {
    let w = parse_witness_lines("BENCH_UNSUPPORTED_SYSCALL_WITNESS: distinct=1 4096=7\n")
        .expect("a syscall-number key is the inventory tail");
    assert_eq!(w.values["unsupported_syscalls_distinct"], 1);
    assert_eq!(w.values.len(), 1);

    let errs = parse_witness_lines("BENCH_UNSUPPORTED_SYSCALL_WITNESS: count=1 4096=7\n")
        .expect_err("a renamed scalar must not hide in the inventory tail");
    assert_eq!(errs.len(), 1);
    assert!(errs[0].to_string().contains("count"), "{}", errs[0]);
}

#[test]
fn a_system_ipc_line_missing_event_port_connects_is_still_a_full_parse() {
    // The field is a tracked scalar like any other: its absence is a
    // line that parses to fewer witnesses, which the anchor check then
    // reports as a recorded witness with no value.
    let w = parse_witness_lines(
        "BENCH_SYSTEM_IPC_WITNESS: shm_creates=0 shm_attaches=0 shm_maps=0 shm_writes=0 \
         cond_creates=0 cond_waits=0 cond_signals=0 event_queue_creates=0 \
         event_queue_references=0 event_queue_enqueues=0 distinct_keys=0\n",
    )
    .expect("every key on the line is tracked");
    assert_eq!(w.values.len(), 11);
    assert!(!w.values.contains_key("system_ipc_event_port_connects"));
}

#[test]
fn tracked_and_diagnostic_lines_are_disjoint_and_reasoned() {
    let tracked = tracked_line_prefixes();
    for (prefix, reason) in diagnostic_lines() {
        assert!(
            !tracked.contains(prefix),
            "{prefix} is both tracked and diagnostic"
        );
        assert!(
            prefix.starts_with("BENCH_") && prefix.ends_with(':'),
            "{prefix} is not a line prefix"
        );
        assert!(!reason.is_empty(), "{prefix} states no reason");
    }
}

#[test]
fn the_unsupported_syscall_count_is_exact_on_first_record() {
    let r = record(None, &obs(&[("unsupported_syscalls_distinct", 3)]));
    assert_eq!(
        r["unsupported_syscalls_distinct"].class,
        WitnessClass::Exact
    );
    let r = record(None, &obs(&[("unsupported_syscalls_distinct", 0)]));
    assert_eq!(
        r["unsupported_syscalls_distinct"].class,
        WitnessClass::Exact,
        "a zero frontier row is held at zero, not merely Absent"
    );
}

#[test]
fn history_appends_nothing_when_nothing_moved() {
    let first = BootHistoryEntry::new_if_changed(
        None,
        100,
        "ProcessExit",
        obs(&[("ldarx", 1)]),
        RunIdentity::default(),
    )
    .unwrap();
    assert!(first.changed.contains(&"steps".to_string()));
    assert!(
        BootHistoryEntry::new_if_changed(
            Some(&first),
            100,
            "ProcessExit",
            obs(&[("ldarx", 1)]),
            RunIdentity::default(),
        )
        .is_none(),
        "an identical run is not a move"
    );
}

#[test]
fn history_names_exactly_what_moved() {
    let first = BootHistoryEntry::new_if_changed(
        None,
        100,
        "ProcessExit",
        obs(&[("ldarx", 1), ("dcbz", 2)]),
        RunIdentity::default(),
    )
    .unwrap();
    let second = BootHistoryEntry::new_if_changed(
        Some(&first),
        101,
        "ProcessExit",
        obs(&[("ldarx", 1), ("dcbz", 5)]),
        RunIdentity::default(),
    )
    .expect("steps and dcbz moved");
    assert_eq!(
        second.changed,
        vec!["dcbz".to_string(), "steps".to_string()]
    );
}

#[test]
fn history_flags_a_witness_that_stopped_being_emitted() {
    let first = BootHistoryEntry::new_if_changed(
        None,
        1,
        "ProcessExit",
        obs(&[("gone", 1)]),
        RunIdentity::default(),
    )
    .unwrap();
    let second = BootHistoryEntry::new_if_changed(
        Some(&first),
        1,
        "ProcessExit",
        obs(&[]),
        RunIdentity::default(),
    )
    .expect("losing a witness is a move");
    assert!(second
        .changed
        .iter()
        .any(|c| c.contains("no longer emitted")));
}

#[test]
fn history_lines_round_trip() {
    let e = BootHistoryEntry::new_if_changed(
        None,
        7,
        "MaxSteps",
        obs(&[("a", 1)]),
        RunIdentity::default(),
    )
    .unwrap();
    let line = render_line(&e).unwrap();
    assert!(line.ends_with('\n'), "one entry per line");
    assert_eq!(parse(&line).unwrap(), vec![e]);
}

#[test]
fn history_parse_names_the_bad_line() {
    let good = render_line(
        &BootHistoryEntry::new_if_changed(
            None,
            1,
            "ProcessExit",
            obs(&[("a", 1)]),
            RunIdentity::default(),
        )
        .unwrap(),
    )
    .unwrap();
    let err = parse(&format!("{good}not json\n")).expect_err("line 2 is not JSON");
    assert_eq!(err.line, 2);
    assert!(err.to_string().starts_with("line 2:"), "got {err}");
}

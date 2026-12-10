//! A put to read-only data and a get at an empty thread-window slot, as
//! the `spu_mfc_storage_exception` capture shows them.
//!
//! On the console each command raises the MFC data-storage interrupt.
//! The kernel sends the group's exception queue the data-storage cause,
//! with MFC_DAR at the command's address, and the read-only line keeps
//! its value. CellGov sends the same event for the get. CellGov maps the
//! read-only line read-write, and the only pages that refuse a put in
//! CellGov are ones the console maps read-write or not at all, so a put
//! that a page refuses stays with the host.

use cellgov_dma::{DmaDirection, DmaRequest};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_lv2::GroupState;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region, RegionAccess};
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};
use cellgov_time::Budget;

use crate::runtime::state::Runtime;

/// The probe whose capture this file replays.
const PROBE: &str = "spu_mfc_storage_exception";

/// The bytes each command of the probe moves.
const LINE: u64 = 128;

/// The value in the first word of the probe's read-only line.
const READ_ONLY_VALUE: u32 = 0x5EED_0001;

/// The words the SPU program puts in its local-store line before a put.
const FILL: u32 = 0xA5A5_A5A5;

/// The report marker of a command that completed.
const EXIT_DONE: u32 = 0x600D;

/// The exception queue the tests connect.
const QUEUE: u32 = 0x8500_0001;

/// One case's answers.
struct Case {
    /// The receive's answer: 0 when the event came.
    received: u32,
    /// The event's source.
    source: u64,
    /// The event's cause.
    cause: u32,
    /// MFC_DAR.
    dar: u64,
    /// How the group's join ended.
    join_cause: u32,
    /// The SPU's report marker.
    marker: u32,
    /// The target line's first word after the case.
    target_after: u32,
}

/// The capture: the read-only line's address and the three cases.
fn console() -> (u64, Vec<Case>) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    let count = word(8) as usize;
    assert_eq!(count, 3);
    assert_eq!(p.len(), 16 + 68 * count);
    let cases = (0..count)
        .map(|k| {
            let at = 16 + 68 * k;
            Case {
                received: word(at),
                source: u64::from(word(at + 64)) << 32 | u64::from(word(at + 4)),
                cause: word(at + 12),
                dar: u64::from(word(at + 16)) << 32 | u64::from(word(at + 20)),
                join_cause: word(at + 32),
                marker: word(at + 48),
                target_after: word(at + 60),
            }
        })
        .collect();
    (u64::from(word(12)), cases)
}

/// Queues one transfer of [`LINE`] bytes, then runs on.
#[derive(Clone)]
struct Mover {
    id: UnitId,
    request: Option<(DmaDirection, u64)>,
}

impl ExecutionUnit for Mover {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let span = |addr| ByteRange::new(GuestAddr::new(addr), LINE).expect("fits");
        let Some((direction, ea)) = self.request.take() else {
            return ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget);
        };
        let (src, dst, payload) = match direction {
            DmaDirection::Put => (span(0), span(ea), Some(vec![0xA5; LINE as usize])),
            DmaDirection::Get => (span(ea), span(0), None),
        };
        let request = DmaRequest::new(direction, src, dst, self.id).expect("equal-length ends");
        effects.push(Effect::DmaEnqueue { request, payload });
        ExecutionStepResult::spent(YieldReason::DmaSubmitted, budget)
    }

    fn snapshot(&self) {}
}

/// Runs one `direction` transfer at `ea` from the only thread of a group
/// whose exception event goes to [`QUEUE`]. Memory holds a read-write
/// page, and a page at `read_only` that refuses writes.
///
/// Returns the events the queue holds, the MFC exception kept for the
/// host, and the first word at `ea` when memory backs it.
fn run(
    direction: DmaDirection,
    ea: u64,
    read_only: u64,
) -> (Vec<(u64, u64, u64)>, bool, Option<u32>) {
    let page = read_only & !0xFFFF;
    let mut memory =
        GuestMemory::from_regions(vec![Region::new(0, 0x1_0000, "data", PageSize::Page64K)])
            .expect("one region");
    memory
        .install_region_with_access(
            page,
            0x1_0000,
            "read-only data",
            PageSize::Page64K,
            RegionAccess::ReservedZeroReadable,
        )
        .expect("clear of the data page");
    let mut rt = Runtime::new(memory, Budget::new(4), 200);
    let unit = rt.registry_mut().register_with(|id| Mover {
        id,
        request: Some((direction, ea)),
    });
    let host = rt.lv2_host_mut();
    assert!(host.event_queues_mut().create_with_id(QUEUE, 8));
    let groups = host.thread_groups_mut();
    let group = groups.create(1).expect("a group id");
    groups.get_mut(group).expect("the group").state = GroupState::Running;
    groups.record_spu(unit, group, 0).expect("slot 0");
    assert!(groups.set_group_event_queue(group, event::GROUP_EXCEPTION, Some(QUEUE)));
    for _ in 0..50 {
        let Ok(mut step) = rt.step() else { break };
        if rt.commit_step(&mut step).is_err() {
            break;
        }
    }
    let events = rt
        .lv2_host()
        .event_queues()
        .lookup(QUEUE)
        .expect("the queue")
        .iter()
        .map(|e| (e.source, e.data2, e.data3))
        .collect();
    let word = ByteRange::new(GuestAddr::new(ea), 4)
        .and_then(|range| rt.memory().read(range))
        .map(|bytes| u32::from_be_bytes(bytes[..].try_into().expect("4 bytes")));
    (events, rt.take_mfc_exception().is_some(), word)
}

/// [CBEA p:120 s:9.1.7] a protection violation raises the MFC data-storage interrupt.
#[test]
fn a_get_at_an_empty_window_slot_sends_the_storage_event_as_on_the_console_and_a_refused_put_stays_with_the_host(
) {
    let (read_only, cases) = console();

    // Case 0: the put to program data completed and landed. No event
    // came, and the group ended with its thread.
    assert_ne!(cases[0].received, 0, "case 0: no exception event");
    assert_eq!(cases[0].join_cause, group_join_cause::ALL_THREADS_EXIT);
    assert_eq!(cases[0].marker, EXIT_DONE, "case 0: the report landed");
    assert_eq!(cases[0].target_after, FILL);
    let (events, kept, word) = run(DmaDirection::Put, 0x100, read_only);
    assert_eq!((events, kept, word), (vec![], false, Some(FILL)), "case 0");

    // (case, the line's first word afterwards). Sorted by case.
    for (k, target_after) in [(1, READ_ONLY_VALUE), (2, 0)] {
        let case = &cases[k];
        assert_eq!(case.received, 0, "case {k}: the event came");
        assert_eq!(case.source, event::GROUP_EXCEPTION_KEY, "case {k}");
        assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
        assert_eq!(case.join_cause, group_join_cause::TERMINATED, "case {k}");
        assert_eq!(case.marker, 0, "case {k}: the SPU stopped at the command");
        assert_eq!(case.target_after, target_after, "case {k}");
    }

    // Case 1: a put that a page refuses stays with the host.
    let (events, kept, _) = run(DmaDirection::Put, cases[1].dar, read_only);
    assert_eq!(
        (events, kept),
        (vec![], true),
        "case 1: the known defect changed: CellGov sent an event for a put \
         that a page refuses; check it against the console's storage event"
    );

    // Case 2: the get at the empty slot sends the console's event.
    let case = &cases[2];
    let (events, kept, _) = run(DmaDirection::Get, case.dar, read_only);
    let [(source, data2, data3)] = events[..] else {
        panic!("case 2: one event, not {events:?}");
    };
    assert_eq!(source, case.source, "case 2");
    assert_eq!(
        data2 & 0xFFFF_FFFF,
        u64::from(case.cause),
        "case 2: the cause"
    );
    assert_eq!(data3, case.dar, "case 2: MFC_DAR");
    assert!(!kept, "case 2: no exception is kept for the host");
}

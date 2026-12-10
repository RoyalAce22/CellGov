//! A put to read-only data and a get at an empty thread-window slot, as
//! the `spu_mfc_storage_exception` capture shows them, and commands on
//! each kind of program segment, as `spu_mfc_segment_access` shows them.
//!
//! On the console each command raises the MFC data-storage interrupt.
//! The kernel sends the group's exception queue the data-storage cause,
//! with MFC_DAR at the command's address, and the read-only line keeps
//! its value. CellGov sends the same event for each.

use cellgov_dma::{DmaDirection, DmaRequest};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_lv2::GroupState;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};
use cellgov_time::Budget;

use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::state::Runtime;

/// The probe whose capture this file replays.
const PROBE: &str = "spu_mfc_storage_exception";

/// The bytes each command of the probe moves.
const LINE: u64 = 128;

/// The value in the first word of the probe's read-only line.
const READ_ONLY_VALUE: u32 = 0x5EED_0001;

/// The words the SPU program puts in its local-store line before a put.
pub(super) const FILL: u32 = 0xA5A5_A5A5;

/// The report marker of a command that completed.
pub(super) const EXIT_DONE: u32 = 0x600D;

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

/// The events a queue holds, as source, data word 2 and data word 3.
pub(super) type Events = Vec<(u64, u64, u64)>;

/// One transfer to queue.
#[derive(Clone, Copy)]
pub(super) struct Issue {
    direction: DmaDirection,
    /// The main-storage address.
    ea: u64,
    /// The bytes moved.
    len: u64,
    /// The MFC command word the transfer stands for, if any.
    word: Option<u32>,
}

impl Issue {
    /// A transfer of [`LINE`] bytes with no command word.
    pub(super) fn new(direction: DmaDirection, ea: u64) -> Self {
        Self {
            direction,
            ea,
            len: LINE,
            word: None,
        }
    }

    /// The same transfer as the command `word`.
    fn command(self, word: u32) -> Self {
        Self {
            word: Some(word),
            ..self
        }
    }

    /// The same transfer of `len` bytes.
    pub(super) fn of(self, len: u64) -> Self {
        Self { len, ..self }
    }
}

/// Queues one transfer, then runs on.
#[derive(Clone)]
struct Mover {
    id: UnitId,
    request: Option<Issue>,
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
        let Some(issue) = self.request.take() else {
            return ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget);
        };
        let span = |addr| ByteRange::new(GuestAddr::new(addr), issue.len).expect("fits");
        let (src, dst, payload) = match issue.direction {
            DmaDirection::Put => (
                span(0),
                span(issue.ea),
                Some(vec![0xA5; issue.len as usize]),
            ),
            DmaDirection::Get => (span(issue.ea), span(0), None),
        };
        let mut request =
            DmaRequest::new(issue.direction, src, dst, self.id).expect("equal-length ends");
        if let Some(word) = issue.word {
            request = request.with_command_word(word);
        }
        effects.push(Effect::DmaEnqueue { request, payload });
        ExecutionStepResult::spent(YieldReason::DmaSubmitted, budget)
    }

    fn snapshot(&self) {}
}

/// Runs one transfer `issue` from the only thread of a group whose
/// exception event goes to [`QUEUE`]. Memory holds a read-write page, and
/// the protected read-only page that holds `read_only`, whose first word
/// is [`READ_ONLY_VALUE`].
///
/// Returns the events the queue holds, the MFC exception kept for the
/// host, and the first word at the transfer's address when memory backs
/// it.
fn run(issue: Issue, read_only: u64) -> (Events, bool, Option<u32>) {
    run_from(issue, read_only, false)
}

/// [`run`], with the issuing unit in a child space whose memory has the
/// same regions and no protected page when `child` is set.
fn run_from(issue: Issue, read_only: u64, child: bool) -> (Events, bool, Option<u32>) {
    let page = read_only & !0xFFFF;
    let regions = vec![
        Region::new(0, 0x1_0000, "data", PageSize::Page64K),
        Region::new(page, 0x1_0000, "main", PageSize::Page64K),
    ];
    run_on(regions, issue, read_only, child, &[], &[])
}

/// [`run_from`] in memory of `regions`, where the read-only page is the
/// page that holds `read_only`. `seeded` gives words the loader writes
/// first, as address and value. `mfc_unmapped` gives the spans that the
/// loader records as MFC-unmapped, as start and length.
pub(super) fn run_on(
    regions: Vec<Region>,
    issue: Issue,
    read_only: u64,
    child: bool,
    seeded: &[(u64, u32)],
    mfc_unmapped: &[(u64, u64)],
) -> (Events, bool, Option<u32>) {
    let (events, kept, words) = run_watching(
        regions,
        issue,
        read_only,
        child,
        seeded,
        mfc_unmapped,
        &[issue.ea],
    );
    (events, kept, words[0])
}

/// [`run_on`], returning the word at each address of `watch` instead of
/// the one at the transfer's.
pub(super) fn run_watching(
    regions: Vec<Region>,
    issue: Issue,
    read_only: u64,
    child: bool,
    seeded: &[(u64, u32)],
    mfc_unmapped: &[(u64, u64)],
    watch: &[u64],
) -> (Events, bool, Vec<Option<u32>>) {
    let child_memory =
        child.then(|| GuestMemory::from_regions(regions.clone()).expect("the regions tile"));
    let mut memory = GuestMemory::from_regions(regions).expect("the regions tile");
    for &(base, len) in mfc_unmapped {
        memory.declare_mfc_unmapped(base, len);
    }
    for &(at, value) in seeded {
        let word = ByteRange::new(GuestAddr::new(at), 4).expect("fits");
        memory
            .apply_commit(word, &value.to_be_bytes())
            .expect("the loader writes the word");
    }
    let line = ByteRange::new(GuestAddr::new(read_only), 4).expect("fits");
    memory
        .apply_commit(line, &READ_ONLY_VALUE.to_be_bytes())
        .expect("the loader writes the line");
    memory.declare_read_only(read_only & !0xFFFF, 0x1_0000);
    memory.protect_read_only();
    let mut rt = Runtime::new(memory, Budget::new(4), 200);
    let unit = rt.registry_mut().register_with(|id| Mover {
        id,
        request: Some(issue),
    });
    if let Some(child_memory) = child_memory {
        let space = AddressSpaceId::new(1);
        rt.create_address_space_with(space, child_memory)
            .expect("a new space");
        rt.assign_unit_space(unit, space).expect("the unit's space");
    }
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
    let words = watch
        .iter()
        .map(|&at| {
            ByteRange::new(GuestAddr::new(at), 4)
                .and_then(|range| rt.memory().read(range))
                .map(|bytes| u32::from_be_bytes(bytes[..].try_into().expect("4 bytes")))
        })
        .collect();
    (events, rt.take_mfc_exception().is_some(), words)
}

/// The `spu_mfc_segment_access` capture: per case the receive's answer,
/// the cause, MFC_DAR, the SPU's report marker and the line's address.
fn segment_access() -> Vec<(u32, u32, u64, u32, u64)> {
    let path = cellgov_micro_suite::required_capture!("spu_mfc_segment_access", "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    let count = word(8) as usize;
    assert_eq!(count, 8);
    assert_eq!(p.len(), 16 + 72 * count);
    (0..count)
        .map(|k| {
            let at = 16 + 72 * k;
            (
                word(at),
                word(at + 12),
                u64::from(word(at + 16)) << 32 | u64::from(word(at + 20)),
                word(at + 48),
                u64::from(word(at + 68)),
            )
        })
        .collect()
}

/// The console maps the text and the PPU data segments, which carry no
/// SPU flags, at no address the MFC translates: a command there raises
/// the data-segment cause. The read-only data page refuses a put past
/// the segment's end, over the whole 64 KiB page.
#[test]
fn spu_commands_on_each_kind_of_segment_answer_as_on_the_console() {
    let cases = segment_access();
    let read_only = cases[5].4;
    let page = read_only & !0xFFFF;
    let regions = || {
        vec![
            Region::new(0, 0x3_0000, "main", PageSize::Page64K),
            Region::new(page, 0x2_0000, "main", PageSize::Page64K),
        ]
    };
    // The loader records the 64 KiB pages of the text and of the PPU
    // data segment as MFC-unmapped.
    let unflagged_pages = [cases[1].4, cases[3].4].map(|line| (line & !0xFFFF, 0x1_0000));
    let storage = Some(event::EXCEPTION_MFC_STORAGE);
    // (case, direction, the console's cause, or None when the command
    // completed). Sorted by case.
    let rows = [
        (0, DmaDirection::Put, None),
        (1, DmaDirection::Put, Some(event::EXCEPTION_MFC_SEGMENT)),
        (2, DmaDirection::Get, Some(event::EXCEPTION_MFC_SEGMENT)),
        (3, DmaDirection::Put, Some(event::EXCEPTION_MFC_SEGMENT)),
        (4, DmaDirection::Get, Some(event::EXCEPTION_MFC_SEGMENT)),
        (5, DmaDirection::Get, None),
        (6, DmaDirection::Put, storage),
        (7, DmaDirection::Put, storage),
    ];
    assert_eq!(rows.len(), cases.len());
    for (k, direction, cause) in rows {
        let (received, console_cause, dar, marker, line) = cases[k];
        match cause {
            None => {
                assert_ne!(received, 0, "case {k}: no event");
                assert_eq!(marker, EXIT_DONE, "case {k}: the command completed");
            }
            Some(cause) => {
                assert_eq!(received, 0, "case {k}: the event came");
                assert_eq!(console_cause, cause, "case {k}");
                assert_eq!(dar, line, "case {k}: MFC_DAR");
                assert_eq!(marker, 0, "case {k}: the SPU stopped at the command");
            }
        }
        let (events, kept, _) = run_on(
            regions(),
            Issue::new(direction, line),
            read_only,
            false,
            &[],
            &unflagged_pages,
        );
        let causes: Vec<(u32, u64)> = events
            .iter()
            .map(|&(_, data2, data3)| ((data2 & 0xFFFF_FFFF) as u32, data3))
            .collect();
        assert!(!kept, "case {k}: no exception is kept for the host");
        let want: Vec<(u32, u64)> = cause.map(|c| (c, line)).into_iter().collect();
        assert_eq!(causes, want, "case {k}");
    }
}

/// [CBEA p:120 s:9.1.7] a protection violation raises the MFC data-storage interrupt.
#[test]
fn a_put_to_read_only_data_and_a_get_at_an_empty_window_slot_send_the_storage_event_as_on_the_console(
) {
    let (read_only, cases) = console();

    // Case 0: the put to program data completed and landed. No event
    // came, and the group ended with its thread.
    assert_ne!(cases[0].received, 0, "case 0: no exception event");
    assert_eq!(cases[0].join_cause, group_join_cause::ALL_THREADS_EXIT);
    assert_eq!(cases[0].marker, EXIT_DONE, "case 0: the report landed");
    assert_eq!(cases[0].target_after, FILL);
    let (events, kept, word) = run(Issue::new(DmaDirection::Put, 0x100), read_only);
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

    // (case, direction, whether a child space issues it, the line's first
    // word afterwards in CellGov). The queue judges a transfer in space 0,
    // whichever space issues it. Sorted by case.
    for (k, direction, child, target_after) in [
        (1, DmaDirection::Put, false, Some(READ_ONLY_VALUE)),
        (1, DmaDirection::Put, true, Some(READ_ONLY_VALUE)),
        (2, DmaDirection::Get, false, None),
    ] {
        let case = &cases[k];
        let (events, kept, word) = run_from(Issue::new(direction, case.dar), read_only, child);
        let [(source, data2, data3)] = events[..] else {
            panic!("case {k}: one event, not {events:?}");
        };
        assert_eq!(source, case.source, "case {k}");
        assert_eq!(
            data2 & 0xFFFF_FFFF,
            u64::from(case.cause),
            "case {k}: the cause"
        );
        assert_eq!(data3, case.dar, "case {k}: MFC_DAR");
        assert!(!kept, "case {k}: no exception is kept for the host");
        assert_eq!(word, target_after, "case {k}: the line afterwards");
    }
}

/// One case of a probe that runs a command in a fresh group of its own.
pub(super) struct Record {
    /// The receive's answer: 0 when the event came.
    pub(super) received: u32,
    /// The event's cause.
    pub(super) cause: u32,
    /// MFC_DAR.
    pub(super) dar: u64,
    /// The SPU's report marker.
    pub(super) marker: u32,
    /// The words the PPU read after the case, from the 60th byte of the
    /// record on, as the probe's header lists them.
    pub(super) after: Vec<u32>,
    /// The target address.
    pub(super) target: u64,
}

/// The capture of `probe`: the header's fourth word (the address that the
/// probe's page logic starts from), and `count` records of `len` bytes
/// that end with `tail_words` words after the target address.
pub(super) fn records(
    probe: &str,
    count: usize,
    len: usize,
    tail_words: usize,
) -> (u64, Vec<Record>) {
    let path = cellgov_micro_suite::required_capture!(probe, "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "{probe}: no step of the probe failed");
    assert_eq!(word(4), 0, "{probe}: the queue destroy succeeded");
    assert_eq!(word(8) as usize, count, "{probe}");
    assert_eq!(p.len(), 16 + len * count, "{probe}");
    let records = (0..count)
        .map(|k| {
            let at = 16 + len * k;
            Record {
                received: word(at),
                cause: word(at + 12),
                dar: u64::from(word(at + 16)) << 32 | u64::from(word(at + 20)),
                marker: word(at + 48),
                after: std::iter::once(word(at + 60))
                    .chain((0..tail_words).map(|i| word(at + 72 + 4 * i)))
                    .collect(),
                target: u64::from(word(at + 68)),
            }
        })
        .collect();
    (u64::from(word(12)), records)
}

/// [CBEA p:120 s:9.1.7] a protection violation raises the MFC data-storage interrupt.
/// [CBEA p:62 s:7.6.5] the CBE ignores the result hint and runs putr as put.
#[test]
fn every_form_of_put_to_read_only_data_sends_the_storage_event_as_on_the_console() {
    use cellgov_ps3_abi::hw::spu as mfc;
    let (read_only, cases) = records("spu_mfc_put_forms_rodata", 10, 72, 0);
    // (case, the command's word, whether the queue judges it: the putllc
    // and the putlluc issue at once and are judged where the SPU unit
    // issues them). Sorted by case.
    let forms = [
        (0, mfc::MFC_PUTR, true),
        (1, mfc::MFC_PUTB, true),
        (2, mfc::MFC_PUTF, true),
        (3, mfc::MFC_PUTRB, true),
        (4, mfc::MFC_PUTRF, true),
        (5, mfc::MFC_PUTL, true),
        (6, mfc::MFC_SNDSIG, true),
        (7, mfc::MFC_PUTLLC, false),
        (8, mfc::MFC_PUTLLUC, false),
        (9, mfc::MFC_PUTQLLUC, true),
    ];
    assert_eq!(forms.len(), cases.len());
    for (k, word, queued) in forms {
        let case = &cases[k];
        assert_eq!(case.received, 0, "case {k}: the event came");
        assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
        assert_eq!(case.dar, read_only, "case {k}: MFC_DAR");
        assert_eq!(case.marker, 0, "case {k}: the SPU stopped at the command");
        assert_eq!(
            case.after,
            [READ_ONLY_VALUE],
            "case {k}: the line kept its value"
        );
        if !queued {
            continue;
        }
        let issue = Issue::new(DmaDirection::Put, case.target).command(word);
        let (events, kept, after) = run(issue, read_only);
        let [(_, data2, data3)] = events[..] else {
            panic!("case {k}: one event, not {events:?}");
        };
        assert_eq!(
            data2 & 0xFFFF_FFFF,
            u64::from(case.cause),
            "case {k}: the cause"
        );
        assert_eq!(data3, case.dar, "case {k}: MFC_DAR");
        assert!(!kept, "case {k}: no exception is kept for the host");
        assert_eq!(
            after,
            Some(READ_ONLY_VALUE),
            "case {k}: the line afterwards"
        );
    }
}

/// A put that starts in a read-write page and runs into the read-only
/// page raises the storage event at the first byte of the read-only page,
/// and lands the bytes before the page.
#[test]
fn a_put_that_runs_into_read_only_data_sends_the_storage_event_and_lands_the_bytes_before_the_page_as_on_the_console(
) {
    let (page, cases) = records("spu_mfc_put_crosses_rodata", 3, 80, 2);
    let below = page - 128;
    let regions = || {
        vec![
            Region::new(0, 0x1_0000, "data", PageSize::Page64K),
            Region::new(page - 0x1_0000, 0x1_0000, "read-write", PageSize::Page64K),
            Region::new(page, 0x1_0000, "main", PageSize::Page64K),
        ]
    };
    // The words the probe fills the 128 bytes below the page with.
    const FIRST: u32 = 0x7A11_0000;
    const LAST: u32 = 0x7A11_001F;
    let seeded = [(below, FIRST), (page - 4, LAST)];
    let watch = [below, page - 4];
    for (k, case) in cases.iter().enumerate() {
        assert_eq!(case.target, below, "case {k}");
    }

    // Case 0: one line in the read-write page lands.
    assert_ne!(cases[0].received, 0, "case 0: no event");
    assert_eq!(cases[0].marker, EXIT_DONE, "case 0: the command completed");
    assert_eq!(cases[0].after[0], FILL, "case 0: the line landed");
    let (events, kept, words) = run_watching(
        regions(),
        Issue::new(DmaDirection::Put, below),
        page + 0x100,
        false,
        &seeded,
        &[],
        &watch,
    );
    assert_eq!((events, kept), (vec![], false), "case 0");
    assert_eq!(words[0], Some(FILL), "case 0");

    // Case 1: two lines, the second in the read-only page.
    let console = &cases[1];
    assert_eq!(console.received, 0, "case 1: the event came");
    assert_eq!(console.cause, event::EXCEPTION_MFC_STORAGE, "case 1");
    assert_eq!(
        console.dar, page,
        "case 1: MFC_DAR is the first byte of the read-only page"
    );
    assert_eq!(console.marker, 0, "case 1: the SPU stopped at the command");
    assert_eq!(
        console.after[..2],
        [FILL, FILL],
        "case 1: the console landed the line before the page"
    );
    let (events, kept, words) = run_watching(
        regions(),
        Issue::new(DmaDirection::Put, below).of(256),
        page + 0x100,
        false,
        &seeded,
        &[],
        &watch,
    );
    let [(_, data2, data3)] = events[..] else {
        panic!("case 1: one event, not {events:?}");
    };
    assert_eq!(data2 & 0xFFFF_FFFF, u64::from(console.cause), "case 1");
    assert_eq!(data3, console.dar, "case 1: MFC_DAR");
    assert!(!kept, "case 1: no exception is kept for the host");
    assert_eq!(
        words,
        console.after[..2]
            .iter()
            .map(|&w| Some(w))
            .collect::<Vec<_>>(),
        "case 1: the line before the page"
    );

    // Case 2: a get of the same two lines completes.
    assert_ne!(cases[2].received, 0, "case 2: no event");
    assert_eq!(cases[2].marker, EXIT_DONE, "case 2: the command completed");
    let (events, kept, _) = run_watching(
        regions(),
        Issue::new(DmaDirection::Get, below).of(256),
        page + 0x100,
        false,
        &seeded,
        &[],
        &watch,
    );
    assert_eq!((events, kept), (vec![], false), "case 2");
}

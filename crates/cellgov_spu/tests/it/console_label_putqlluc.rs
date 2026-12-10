//! An SPU putqlluc on an RSX label line, as the `spu_rsx_label_putqlluc`
//! capture shows it, run through the runtime.
//!
//! The console maps the label block caching-inhibited. There a putqlluc
//! raises the MFC data-storage interrupt, MFC_DAR names the first byte
//! of the line, and the line keeps its bytes. The kernel stops the
//! group and sends the group's exception queue the event. A putqlluc on
//! program data completes. CellGov refuses the same putqlluc with the
//! same class at the same address, and sends the same event.

use cellgov_core::Runtime;
use cellgov_dma::MfcCommandError;
use cellgov_lv2::GroupState;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{
    MFC_CMD, MFC_EAH, MFC_EAL, MFC_LSA, MFC_PUTQLLUC, MFC_RD_TAG_STAT, MFC_TAG_ID, MFC_WR_TAG_MASK,
    MFC_WR_TAG_UPDATE,
};
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};
use cellgov_spu::SpuExecutionUnit;
use cellgov_time::Budget;

use crate::asm::{rdch, stop, wrch};
use crate::support::loaded_spu;

const PROBE: &str = "spu_rsx_label_putqlluc";

/// The bytes of one case record in the capture.
const RECORD: usize = 84;

/// The value the probe stores in each case's target word, ORed with the
/// case number.
const TARGET_VALUE: u32 = 0x5EED_0000;

/// The words the probe's SPU program puts in its local-store line.
const FILL: u32 = 0xA5A5_A5A5;

/// The tag group the probe's putqlluc uses.
const TAG: u32 = 1;

/// The local-store line the putqlluc moves.
const LS_LINE: usize = 0x400;

/// The local-store address of the tag-status read in the probe's SPU
/// program, where the SPU waits after the putqlluc. The program here
/// puts its own tag-status read at the same address.
const TAG_READ: u32 = 0x104;

/// The size of the block that holds the label, which the console maps
/// caching-inhibited.
const BLOCK: u64 = 0x1_0000;

/// The exception queue the group-level test connects.
const QUEUE: u32 = 0x8500_0001;

/// One case's answers.
struct Case {
    /// The receive's answer: 0 when the event came.
    received: u32,
    /// The event's source.
    source: u64,
    /// The event's first data word.
    data1: u64,
    /// The high word of the event's second data word: SPU_NPC.
    npc: u32,
    /// The event's cause.
    cause: u32,
    /// MFC_DAR.
    dar: u64,
    /// How the group's join ended.
    join_cause: u32,
    /// The SPU's report marker: 0x600D when the report landed, else 0.
    marker: u32,
    /// The tag status the SPU read.
    tag_status: u32,
    /// The target word after the case.
    target_after: u32,
    /// The group id the PPU got.
    group: u32,
    /// The thread id the PPU got.
    thread: u32,
}

/// The capture: label 64's address and the three cases.
fn console() -> (u32, Vec<Case>) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    let pair = |high: usize, low: usize| u64::from(word(high)) << 32 | u64::from(word(low));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    let count = word(8) as usize;
    assert_eq!(count, 3);
    assert_eq!(p.len(), 16 + RECORD * count);
    let cases = (0..count)
        .map(|k| {
            let at = 16 + RECORD * k;
            Case {
                received: word(at),
                source: pair(at + 64, at + 4),
                data1: pair(at + 68, at + 72),
                npc: word(at + 8),
                cause: word(at + 12),
                dar: pair(at + 16, at + 20),
                join_cause: word(at + 32),
                marker: word(at + 48),
                tag_status: word(at + 52),
                target_after: word(at + 60),
                group: word(at + 76),
                thread: word(at + 80),
            }
        })
        .collect();
    (word(12), cases)
}

/// What one putqlluc did in CellGov.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The refusal the runtime kept for the host.
    refusal: Option<MfcCommandError>,
    /// The tag status the SPU read, when it got past the wait.
    tag_status: Option<u32>,
    /// The word at `ea` afterwards.
    word: u32,
    /// The events the exception queue holds: source and three data words.
    events: Vec<[u64; 4]>,
}

/// Memory with the label block mapped caching-inhibited around `label`,
/// plain blocks on each side of it, and `value` in `ea`'s word.
fn memory_around(label: u32, ea: u64, value: u32) -> GuestMemory {
    let block = u64::from(label & !0xFFFF);
    let plain =
        |base: u64, name: &'static str| Region::new(base, BLOCK as usize, name, PageSize::Page64K);
    let mut memory = GuestMemory::from_regions(vec![
        Region::new(0, 0x1000, "flat", PageSize::Page64K),
        plain(block - BLOCK, "block below the label block"),
        plain(block + BLOCK, "block above the label block"),
    ])
    .expect("the blocks are disjoint");
    memory
        .install_caching_inhibited_region(
            block,
            BLOCK as usize,
            "rsx label block",
            PageSize::Page64K,
        )
        .expect("the label block is free");
    let word = ByteRange::new(GuestAddr::new(ea), 4).expect("in range");
    memory
        .apply_commit(word, &value.to_be_bytes())
        .expect("the word is backed");
    memory
}

/// An SPU that runs a putqlluc at `ea` and waits for its tag group, with
/// the tag-status read at [`TAG_READ`].
fn putqlluc_spu(id: cellgov_event::UnitId, ea: u64) -> SpuExecutionUnit {
    let program = [
        wrch(MFC_LSA, 10),
        wrch(MFC_EAH, 11),
        wrch(MFC_EAL, 12),
        wrch(MFC_TAG_ID, 14),
        wrch(MFC_CMD, 13),
        wrch(MFC_WR_TAG_MASK, 15),
        wrch(MFC_WR_TAG_UPDATE, 16),
        rdch(20, MFC_RD_TAG_STAT),
        stop(0),
    ];
    let start = TAG_READ - 7 * 4;
    let mut spu = loaded_spu(
        id,
        &[],
        &[
            (10, LS_LINE as u32),
            (11, (ea >> 32) as u32),
            (12, ea as u32),
            (13, MFC_PUTQLLUC),
            (14, TAG),
            (15, 1 << TAG),
            // Wait for every group the mask names.
            (16, 2),
        ],
    );
    let state = spu.state_mut();
    for (i, word) in program.iter().enumerate() {
        let at = start as usize + i * 4;
        state.ls[at..at + 4].copy_from_slice(&word.to_be_bytes());
    }
    state.pc = start;
    state.ls[LS_LINE..LS_LINE + 128].fill(0xA5);
    spu
}

/// Runs a putqlluc at `ea` on one SPU, with the label block mapped
/// caching-inhibited around `label` and `ea`'s word holding `value`.
///
/// With `in_group`, the SPU is the only thread of a running group whose
/// exception event goes to [`QUEUE`]. The second answer is the group id
/// and the thread id, when the SPU is in a group.
fn run(ea: u64, label: u32, value: u32, in_group: bool) -> (Outcome, Option<(u32, u32)>) {
    let memory = memory_around(label, ea, value);
    let mut rt = Runtime::new(memory, Budget::new(100), 400);
    let unit = rt.register_unit_with(|id| putqlluc_spu(id, ea));
    let ids = in_group.then(|| {
        let host = rt.lv2_host_mut();
        assert!(host.event_queues_mut().create_with_id(QUEUE, 8));
        let groups = host.thread_groups_mut();
        let group = groups.create(1).expect("a group id");
        groups.get_mut(group).expect("the group").state = GroupState::Running;
        groups.record_spu(unit, group, 0).expect("slot 0");
        assert!(groups.set_group_event_queue(group, event::GROUP_EXCEPTION, Some(QUEUE)));
        let thread = groups.live_thread_of(unit).expect("the thread id");
        (group, thread)
    });
    for _ in 0..100 {
        let Ok(mut step) = rt.step() else { break };
        if rt.commit_step(&mut step).is_err() {
            break;
        }
    }
    let state = rt
        .registry()
        .get(unit)
        .and_then(|unit| unit.as_any().downcast_ref::<SpuExecutionUnit>())
        .expect("an SPU unit")
        .state()
        .clone();
    let word = ByteRange::new(GuestAddr::new(ea), 4).expect("in range");
    let after = rt.memory().read(word).expect("the word is backed");
    let word = u32::from_be_bytes(after[..].try_into().expect("4 bytes"));
    let events = rt
        .lv2_host()
        .event_queues()
        .lookup(QUEUE)
        .map(|queue| {
            queue
                .iter()
                .map(|e| [e.source, e.data1, e.data2, e.data3])
                .collect()
        })
        .unwrap_or_default();
    let outcome = Outcome {
        refusal: rt
            .take_mfc_exception()
            .map(|exception| exception.command.error),
        tag_status: (state.pc > TAG_READ).then(|| state.reg_word(20)),
        word,
        events,
    };
    (outcome, ids)
}

/// [CBEA p:66 s:7.8] a putqlluc on caching-inhibited storage is undefined, and it can raise a class 1 MFC interrupt.
#[test]
fn a_putqlluc_on_a_label_line_is_a_data_storage_fault_at_the_line_as_on_the_console() {
    let (label, cases) = console();

    // Case 0: the putqlluc on program data completed and wrote its line.
    // No event came, and the group ended with its thread.
    assert_ne!(cases[0].received, 0, "case 0: no exception event");
    assert_eq!(cases[0].join_cause, group_join_cause::ALL_THREADS_EXIT);
    assert_eq!(cases[0].marker, 0x600D, "case 0: the report landed");
    assert_eq!(cases[0].tag_status, 1 << TAG);
    assert_eq!(cases[0].target_after, FILL);
    assert_eq!(
        run(0x100, label, TARGET_VALUE, false).0,
        Outcome {
            refusal: None,
            tag_status: Some(1 << TAG),
            word: FILL,
            events: vec![],
        }
    );

    // (case, the address's offset in its line). Sorted by case.
    let rows = [(1, 0), (2, 0x14)];
    for (k, offset) in rows {
        let case = &cases[k];
        assert_eq!(case.received, 0, "case {k}: the event came");
        assert_eq!(case.join_cause, group_join_cause::TERMINATED, "case {k}");
        assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
        assert_eq!(case.dar, u64::from(label), "case {k}: MFC_DAR");
        assert_eq!(case.marker, 0, "case {k}: the SPU stopped at the command");
        let value = TARGET_VALUE | k as u32;
        assert_eq!(case.target_after, value, "case {k}");
        assert_eq!(
            run(u64::from(label + offset), label, value, false).0,
            Outcome {
                refusal: Some(MfcCommandError::DataStorage {
                    ea: u64::from(label)
                }),
                tag_status: None,
                word: value,
                events: vec![],
            },
            "case {k}"
        );
    }
}

/// [CBEA p:120 s:9.1.7] a protection violation raises the MFC data-storage interrupt.
#[test]
fn a_putqlluc_on_a_label_line_sends_the_group_the_console_exception_event() {
    let (label, cases) = console();
    // (case, the address's offset in its line). Sorted by case.
    let rows = [(1, 0), (2, 0x14)];
    for (k, offset) in rows {
        let case = &cases[k];
        assert_eq!(case.received, 0, "case {k}: the event came");
        assert_eq!(case.join_cause, group_join_cause::TERMINATED, "case {k}");
        assert_eq!(case.npc, TAG_READ, "case {k}: the SPU waits at the read");
        assert_eq!(
            case.data1,
            u64::from(case.group) << 32 | u64::from(case.thread),
            "case {k}: data1 names the group and the thread"
        );
        let value = TARGET_VALUE | k as u32;
        let (outcome, ids) = run(u64::from(label + offset), label, value, true);
        let (group, thread) = ids.expect("the SPU is in a group");
        assert_eq!(
            outcome,
            Outcome {
                refusal: None,
                tag_status: None,
                word: case.target_after,
                events: vec![[
                    case.source,
                    u64::from(group) << 32 | u64::from(thread),
                    u64::from(case.npc) << 32 | u64::from(case.cause),
                    case.dar,
                ]],
            },
            "case {k}"
        );
    }
}

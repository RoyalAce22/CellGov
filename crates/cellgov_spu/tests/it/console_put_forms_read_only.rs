//! Every form of put, a signal write and the lock-line writes on a line
//! of the program's read-only data, as the `spu_mfc_put_forms_rodata`
//! capture shows them, run through the runtime.
//!
//! The console refuses each with the MFC data-storage interrupt: the
//! kernel stops the group, sends its exception queue the data-storage
//! cause, MFC_DAR names the line, and the line keeps its value. CellGov
//! sends the same event.

use cellgov_core::Runtime;
use cellgov_lv2::GroupState;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{
    MFC_CMD, MFC_EAH, MFC_EAL, MFC_GETLLAR, MFC_LSA, MFC_PUTB, MFC_PUTF, MFC_PUTL, MFC_PUTLLC,
    MFC_PUTLLUC, MFC_PUTQLLUC, MFC_PUTR, MFC_PUTRB, MFC_PUTRF, MFC_RD_ATOMIC_STAT, MFC_RD_TAG_STAT,
    MFC_SIZE, MFC_SNDSIG, MFC_TAG_ID, MFC_WR_TAG_MASK, MFC_WR_TAG_UPDATE,
};
use cellgov_ps3_abi::lv2::spu::event;
use cellgov_time::Budget;

use crate::asm::{rdch, stop, wrch};
use crate::support::loaded_spu;

/// The probe whose capture this file replays.
const PROBE: &str = "spu_mfc_put_forms_rodata";

/// The bytes of one case record in the capture.
const RECORD: usize = 72;

/// The value in the first word of the probe's read-only line.
const READ_ONLY_VALUE: u32 = 0x5EED_0001;

/// The words the probe's SPU program puts in its local-store line.
const FILL: u32 = 0xA5A5_A5A5;

/// The local-store line the commands move.
const LS_LINE: usize = 0x400;

/// Where the list of the putl case sits in local store.
const LS_LIST: usize = 0x500;

/// The tag group the commands use.
const TAG: u32 = 1;

/// The exception queue the tests connect.
const QUEUE: u32 = 0x8500_0001;

/// How the SPU waits after a command, as the probe's program does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wait {
    /// For its tag group.
    Tag,
    /// For the atomic status.
    Atomic,
}

/// One case's answers on the console.
struct Case {
    /// The receive's answer: 0 when the event came.
    received: u32,
    /// The event's cause.
    cause: u32,
    /// MFC_DAR.
    dar: u64,
    /// The SPU's report marker: 0x600D when the report landed, else 0.
    marker: u32,
    /// The line's first word after the case.
    line_after: u32,
}

/// The capture: the read-only line's address and its ten cases.
fn console() -> (u32, Vec<Case>) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    let count = word(8) as usize;
    assert_eq!(count, 10);
    assert_eq!(p.len(), 16 + RECORD * count);
    let cases = (0..count)
        .map(|k| {
            let at = 16 + RECORD * k;
            Case {
                received: word(at),
                cause: word(at + 12),
                dar: u64::from(word(at + 16)) << 32 | u64::from(word(at + 20)),
                marker: word(at + 48),
                line_after: word(at + 60),
            }
        })
        .collect();
    (word(12), cases)
}

/// What one command did in CellGov.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The events the exception queue holds: cause and MFC_DAR.
    events: Vec<(u32, u64)>,
    /// Whether the runtime kept an MFC exception for the host.
    kept: bool,
    /// The first word of the line afterwards.
    word: u32,
}

/// The program that issues the command on the registers below, then waits.
fn program(commands: &[u32], wait: Wait) -> Vec<u32> {
    let mut words = vec![
        wrch(MFC_LSA, 10),
        wrch(MFC_EAH, 11),
        wrch(MFC_EAL, 12),
        wrch(MFC_SIZE, 13),
        wrch(MFC_TAG_ID, 14),
    ];
    for (i, &command) in commands.iter().enumerate() {
        words.push(wrch(MFC_CMD, 20 + i as u32));
        if command == MFC_GETLLAR {
            words.push(rdch(30, MFC_RD_ATOMIC_STAT));
        }
    }
    match wait {
        Wait::Tag => words.extend([
            wrch(MFC_WR_TAG_MASK, 15),
            wrch(MFC_WR_TAG_UPDATE, 16),
            rdch(31, MFC_RD_TAG_STAT),
        ]),
        Wait::Atomic => words.push(rdch(31, MFC_RD_ATOMIC_STAT)),
    }
    words.push(stop(0));
    words
}

/// Runs `commands` from the only thread of a group whose exception event
/// goes to [`QUEUE`]. The first command names `ea` (or, for a list put,
/// a list of one element at `ea`) and moves `size` bytes. Memory holds a
/// protected read-only page that holds `ea` when `read_only` is set, and
/// a writable page otherwise; the line's first word is
/// [`READ_ONLY_VALUE`].
fn run(commands: &[u32], wait: Wait, ea: u64, size: u32, read_only: bool) -> Outcome {
    let page = ea & !0xFFFF;
    let mut memory = GuestMemory::from_regions(vec![
        Region::new(0, 0x1000, "flat", PageSize::Page64K),
        Region::new(page, 0x1_0000, "main", PageSize::Page64K),
    ])
    .expect("the regions are disjoint");
    let word = ByteRange::new(GuestAddr::new(ea), 4).expect("in range");
    memory
        .apply_commit(word, &READ_ONLY_VALUE.to_be_bytes())
        .expect("the word is backed");
    if read_only {
        memory.declare_read_only(page, 0x1_0000);
        memory.protect_read_only();
    }
    let mut rt = Runtime::new(memory, Budget::new(200), 800);
    let list = commands[0] == MFC_PUTL;
    let mut regs = vec![
        (10, LS_LINE as u32),
        (11, (ea >> 32) as u32),
        (12, if list { LS_LIST as u32 } else { ea as u32 }),
        (13, if list { 8 } else { size }),
        (14, TAG),
        (15, 1 << TAG),
        // Wait for every group the mask names.
        (16, 2),
    ];
    regs.extend(
        commands
            .iter()
            .enumerate()
            .map(|(i, &command)| (20 + i as u8, command)),
    );
    let unit = rt.register_unit_with(|id| {
        let mut spu = loaded_spu(id, &program(commands, wait), &regs);
        let ls = &mut spu.state_mut().ls;
        ls[LS_LINE..LS_LINE + 128].fill(0xA5);
        if list {
            // One element: no stall-and-notify, 128 bytes at `ea`.
            ls[LS_LIST..LS_LIST + 4].copy_from_slice(&128u32.to_be_bytes());
            ls[LS_LIST + 4..LS_LIST + 8].copy_from_slice(&(ea as u32).to_be_bytes());
        }
        spu
    });
    let host = rt.lv2_host_mut();
    assert!(host.event_queues_mut().create_with_id(QUEUE, 8));
    let groups = host.thread_groups_mut();
    let group = groups.create(1).expect("a group id");
    groups.get_mut(group).expect("the group").state = GroupState::Running;
    groups.record_spu(unit, group, 0).expect("slot 0");
    assert!(groups.set_group_event_queue(group, event::GROUP_EXCEPTION, Some(QUEUE)));
    for _ in 0..200 {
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
        .map(|e| ((e.data2 & 0xFFFF_FFFF) as u32, e.data3))
        .collect();
    let kept = rt.take_mfc_exception().is_some();
    let after = rt.memory().read(word).expect("the word is backed");
    Outcome {
        events,
        kept,
        word: u32::from_be_bytes(after[..].try_into().expect("4 bytes")),
    }
}

/// [CBEA p:120 s:9.1.7] a protection violation raises the MFC data-storage interrupt.
/// [CBEA p:62 s:7.6.5] the CBE ignores the result hint and runs putr as put.
#[test]
fn every_form_of_put_to_a_read_only_line_sends_the_group_the_console_storage_event() {
    // (case, the commands the SPU issues, how it waits, the bytes the
    // first moves). Sorted by case.
    let rows: [(usize, &[u32], Wait, u32); 10] = [
        (0, &[MFC_PUTR], Wait::Tag, 128),
        (1, &[MFC_PUTB], Wait::Tag, 128),
        (2, &[MFC_PUTF], Wait::Tag, 128),
        (3, &[MFC_PUTRB], Wait::Tag, 128),
        (4, &[MFC_PUTRF], Wait::Tag, 128),
        (5, &[MFC_PUTL], Wait::Tag, 128),
        (6, &[MFC_SNDSIG], Wait::Tag, 4),
        (7, &[MFC_GETLLAR, MFC_PUTLLC], Wait::Atomic, 128),
        (8, &[MFC_PUTLLUC], Wait::Atomic, 128),
        (9, &[MFC_PUTQLLUC], Wait::Tag, 128),
    ];
    let (line, cases) = console();
    for (k, commands, wait, size) in rows {
        let case = &cases[k];
        assert_eq!(case.received, 0, "case {k}: the event came");
        assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
        assert_eq!(case.dar, u64::from(line), "case {k}: MFC_DAR");
        assert_eq!(case.marker, 0, "case {k}: the SPU stopped at the command");
        assert_eq!(
            case.line_after, READ_ONLY_VALUE,
            "case {k}: the line kept its value"
        );
        assert_eq!(
            run(commands, wait, u64::from(line), size, true),
            Outcome {
                events: vec![(case.cause, case.dar)],
                kept: false,
                word: READ_ONLY_VALUE,
            },
            "case {k}"
        );
    }
}

/// The same putlluc and putr on a line that takes writes complete, and
/// land.
#[test]
fn a_putlluc_and_a_putr_on_a_writable_line_complete_and_land() {
    let (line, _) = console();
    // (the commands, how the SPU waits). The word is the line's first.
    for (commands, wait) in [
        (&[MFC_PUTLLUC][..], Wait::Atomic),
        (&[MFC_PUTR][..], Wait::Tag),
    ] {
        assert_eq!(
            run(commands, wait, u64::from(line), 128, false),
            Outcome {
                events: vec![],
                kept: false,
                word: FILL,
            },
            "command 0x{:x}",
            commands[0]
        );
    }
}

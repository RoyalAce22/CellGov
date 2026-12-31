//! What waits behind a translation fault, and what continues.

use crate::command::{InvalidMfcCommand, MfcCommandError, MfcParameters};
use crate::completion::DmaCompletion;
use crate::queue::{DmaQueue, DueCommands};
use crate::request::{DmaDirection, DmaRequest, MfcOrdering, MfcQueue};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::{
    MfcTagId, MFC_GET, MFC_GETF, MFC_GETLLAR, MFC_PUTB, MFC_PUTLLC, MFC_PUTLLUC, MFC_PUTQLLUC,
    MFC_SDCRZ,
};
use cellgov_time::GuestTicks;
use MfcOrdering::{Fence, None as Plain, QueueBarrier, TagBarrier};
use MfcQueue::{Proxy, Spu};

const A: UnitId = UnitId::new(1);
const PAGE_FAULT: MfcCommandError = MfcCommandError::DataStorage { ea: 0x1000 };
const INHIBITED: MfcCommandError = MfcCommandError::AtomicCachingInhibited { ea: 0x1000 };

/// Whether an entry of a command translates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Hit,
    Miss,
}
use Part::{Hit, Miss};

/// A command: its queue, its tag, its ordering and its queued entries.
type Command = (MfcQueue, u8, MfcOrdering, &'static [Part]);

fn request(command: Command) -> DmaRequest {
    request_of(A, command)
}

fn request_of(issuer: UnitId, (queue, tag, ordering, _): Command) -> DmaRequest {
    let range = ByteRange::new(GuestAddr::new(0), 0x10).unwrap();
    let request = DmaRequest::new(DmaDirection::Get, range, range, issuer)
        .unwrap()
        .with_tag_id(MfcTagId::new(tag).unwrap())
        .with_ordering(ordering);
    match queue {
        Spu => request,
        Proxy => request.with_proxy_queue(),
    }
}

/// A queue that holds the entries of `commands`, one tick apart, with the
/// tick of each entry that does not translate.
fn queue(commands: &[Command]) -> (DmaQueue, Vec<u64>) {
    let (mut q, mut tick, mut misses) = (DmaQueue::new(), 0, Vec::new());
    for &command in commands {
        let parts = command.3;
        for (i, part) in parts.iter().enumerate() {
            tick += 1;
            if *part == Miss {
                misses.push(tick);
            }
            let request = match i + 1 == parts.len() {
                true => request(command),
                false => request(command).without_slot(),
            };
            q.enqueue(DmaCompletion::new(request, GuestTicks::new(tick)), None);
        }
    }
    (q, misses)
}

fn drain(q: &mut DmaQueue, misses: &[u64]) -> DueCommands {
    q.process_due_translating(GuestTicks::new(1000), |c, _| {
        misses
            .contains(&c.completion_time().raw())
            .then_some(PAGE_FAULT)
    })
}

fn ticks(due: &DueCommands) -> Vec<u64> {
    let ticks = due.completions.iter();
    ticks.map(|(c, _)| c.completion_time().raw()).collect()
}

fn refused(word: u32, tag: u32, error: MfcCommandError) -> InvalidMfcCommand {
    InvalidMfcCommand {
        word,
        params: MfcParameters {
            lsa: 0,
            eah: 0,
            eal: 0x1000,
            size: 0x10,
            tag,
        },
        error,
    }
}

/// [CBEA p:226 s:15.9] the MFC follows all ordering rules when it goes on past a translation fault, and only one fault can be outstanding.
/// [CBEA p:69 s:7.9] a fence orders the command after every preceding command in its tag group; a barrier orders the later commands of the group after those too.
/// [CBEA p:72 s:7.9.3] subsequent commands in the queue begin when the barrier command completes.
/// [CBE-Handbook p:509 s:19] the MFC chooses commands from one queue without regard to the other.
#[test]
fn a_fault_holds_the_commands_that_depend_on_it_and_no_other() {
    // (case, commands, ticks that complete, count of stalled commands). The
    // first miss of each case raises.
    let rows: [(&str, &[Command], &[u64], usize); 10] = [
        (
            "no ordering",
            &[
                (Spu, 1, Plain, &[Miss]),
                (Spu, 1, Plain, &[Hit]),
                (Spu, 2, Plain, &[Hit]),
                (Proxy, 1, Plain, &[Hit]),
            ],
            &[2, 3, 4],
            0,
        ),
        (
            "a fence",
            &[
                (Spu, 1, Plain, &[Miss]),
                (Spu, 1, Fence, &[Hit]),
                (Spu, 1, Plain, &[Hit]),
                (Spu, 2, Fence, &[Hit]),
                (Proxy, 1, Fence, &[Hit]),
            ],
            &[3, 4, 5],
            0,
        ),
        (
            "a tag barrier",
            &[
                (Spu, 1, Plain, &[Miss]),
                (Spu, 1, TagBarrier, &[Hit]),
                (Spu, 1, Plain, &[Hit]),
                (Spu, 2, TagBarrier, &[Hit]),
                (Spu, 2, Plain, &[Hit]),
            ],
            &[4, 5],
            0,
        ),
        (
            "a barrier command",
            &[
                (Spu, 1, Plain, &[Miss]),
                (Spu, 2, QueueBarrier, &[Hit]),
                (Spu, 3, Plain, &[Hit]),
                (Proxy, 3, Plain, &[Hit]),
            ],
            &[4],
            0,
        ),
        (
            "a barrier command behind a held fence",
            &[
                (Spu, 1, Plain, &[Miss]),
                (Spu, 1, Fence, &[Hit]),
                (Spu, 2, Plain, &[Hit]),
                (Spu, 2, QueueBarrier, &[Hit]),
                (Spu, 3, Plain, &[Hit]),
            ],
            &[3],
            0,
        ),
        (
            "the fault is a tag barrier",
            &[
                (Spu, 1, TagBarrier, &[Miss, Hit]),
                (Spu, 1, Plain, &[Hit]),
                (Spu, 1, Fence, &[Hit]),
            ],
            &[3],
            0,
        ),
        (
            "the rest of the command",
            &[
                (Spu, 1, Plain, &[Hit, Miss, Hit, Hit]),
                (Spu, 1, Plain, &[Hit, Hit]),
            ],
            &[1, 5, 6],
            0,
        ),
        (
            "a fault in the proxy queue",
            &[
                (Proxy, 1, Plain, &[Miss]),
                (Spu, 1, Fence, &[Hit]),
                (Proxy, 1, Fence, &[Hit]),
            ],
            &[2],
            0,
        ),
        (
            "a second fault, in the other queue",
            &[
                (Spu, 1, Plain, &[Miss]),
                (Proxy, 2, Plain, &[Miss]),
                (Proxy, 2, Fence, &[Hit]),
                (Proxy, 1, Fence, &[Hit]),
            ],
            &[4],
            1,
        ),
        (
            "a command that depends on the fault and would fault too",
            &[(Spu, 1, Plain, &[Miss]), (Spu, 1, Fence, &[Miss])],
            &[],
            0,
        ),
    ];
    for (case, commands, completed, stalled) in rows {
        let (mut q, misses) = queue(commands);
        let due = drain(&mut q, &misses);
        assert_eq!(ticks(&due), completed, "{case}");
        assert_eq!(
            (due.raised.len(), due.stalled.len()),
            (1, stalled),
            "{case}"
        );
        assert_eq!(q.next_event_time(), None, "{case}");
        assert!(!q.suspended(A), "{case}");
        assert_eq!(q.sync_partial(), q.sync_partial_from_scratch(), "{case}");
        let reached = completed.len() + 1 + stalled;
        assert_eq!(due.issuers().count(), reached, "{case}");
        let again = drain(&mut q, &misses);
        assert_eq!(again.issuers().count(), 0, "{case}: a second drain");
    }

    // The MFC of another unit has its own ordering and its own fault.
    let (mut q, _) = queue(&[(Spu, 1, Plain, &[Miss])]);
    for (tick, ordering) in [(2, Fence), (3, Plain)] {
        let request = request_of(UnitId::new(2), (Spu, 1, ordering, &[]));
        q.enqueue(DmaCompletion::new(request, GuestTicks::new(tick)), None);
    }
    let due = drain(&mut q, &[1, 3]);
    assert_eq!(ticks(&due), [2], "another unit's fence");
    assert_eq!(
        (due.raised.len(), due.stalled.len()),
        (2, 0),
        "another unit's fault"
    );
}

/// [CBEA p:227 s:15.10] a command error suspends the operations of both MFC command queues.
/// [CBE-Handbook p:284 s:9.8.3.1 Table 9-36] an atomic access to a caching-inhibited page suspends the DMA controller.
/// [CBE-Handbook p:285 s:9.8.3.1 Table 9-36] a page fault does not suspend it.
#[test]
fn a_command_error_and_an_inhibited_atomic_suspend_both_queues_and_a_page_fault_does_not() {
    for (word, error, suspends) in [
        (MFC_GET, MfcCommandError::SizeUnaligned(3), true),
        (MFC_GETLLAR, INHIBITED, true),
        (MFC_PUTQLLUC, INHIBITED, true),
        (MFC_PUTQLLUC, PAGE_FAULT, false),
        (MFC_GETLLAR, PAGE_FAULT, false),
    ] {
        let (mut q, _) = queue(&[(Spu, 2, Plain, &[Hit]), (Proxy, 2, Plain, &[Hit])]);
        q.enqueue_invalid(GuestTicks::new(0), A, refused(word, 1, error));
        let due = drain(&mut q, &[]);
        assert_eq!(due.raised.len(), 1, "{word:#x} {error:?}");
        assert_eq!(q.suspended(A), suspends, "{word:#x} {error:?}");
        let landed = if suspends { 0 } else { 2 };
        assert_eq!(due.completions.len(), landed, "{word:#x} {error:?}");
    }
}

/// [CBE-Handbook p:117 s:4.3.7.1] after the first outstanding exception, the MFC gets every other translation exception as a miss.
#[test]
fn behind_a_page_fault_an_inhibited_atomic_stalls_and_a_command_error_suspends() {
    for (error, raised, stalled) in [(INHIBITED, 1, 1), (MfcCommandError::SizeUnaligned(3), 2, 0)] {
        let (mut q, misses) = queue(&[(Spu, 1, Plain, &[Miss]), (Spu, 2, Plain, &[Hit])]);
        q.enqueue_invalid(GuestTicks::new(1), A, refused(MFC_PUTQLLUC, 3, error));
        let due = drain(&mut q, &misses);
        assert_eq!(
            (due.raised.len(), due.stalled.len(), due.completions.len()),
            (raised, stalled, stalled),
            "{error:?}"
        );
        assert_eq!(q.suspended(A), stalled == 0, "{error:?}");
    }
}

/// [CBEA p:226 s:15.9] the MFC does not process a command that depends on one that waits for a translation fault.
#[test]
fn a_command_error_that_depends_on_a_fault_raises_and_a_second_fault_does_not() {
    const UNALIGNED: MfcCommandError = MfcCommandError::SizeUnaligned(3);
    const BAD_TAG: MfcCommandError = MfcCommandError::ReservedTagBits(0x21);
    let fault: &[Command] = &[(Spu, 1, Plain, &[Miss])];
    let barrier: &[Command] = &[(Spu, 1, Plain, &[Miss]), (Spu, 2, QueueBarrier, &[Hit])];
    // (commands ahead, word, tag, error, whether it raises too)
    for (ahead, word, tag, error, raises) in [
        (fault, MFC_GET, 1, UNALIGNED, true),
        (fault, MFC_GETF, 1, UNALIGNED, true),
        (fault, MFC_GETF, 1, PAGE_FAULT, false),
        (fault, MFC_PUTB, 1, UNALIGNED, true),
        (fault, MFC_PUTB, 1, PAGE_FAULT, false),
        (barrier, MFC_GET, 2, UNALIGNED, true),
        (barrier, MFC_GET, 2, PAGE_FAULT, false),
        (barrier, MFC_GET, 0x21, BAD_TAG, true),
    ] {
        let case = format!("{word:#x} tag {tag:#x} {error:?}");
        let (mut q, misses) = queue(ahead);
        q.enqueue_invalid(GuestTicks::new(9), A, refused(word, tag, error));
        let due = drain(&mut q, &misses);
        let raised: Vec<_> = due.raised.iter().map(|r| r.command.error).collect();
        let second = raises.then_some(error);
        let want: Vec<_> = [PAGE_FAULT].into_iter().chain(second).collect();
        assert_eq!(raised, want, "{case}");
        assert_eq!((due.stalled.len(), ticks(&due)), (0, vec![]), "{case}");
        assert_eq!(q.suspended(A), raises, "{case}");
        assert_eq!(q.next_event_time(), None, "{case}");
    }

    // The bad element of a list behind an element that faults, and behind
    // one that a held barrier holds. A list is behind such a barrier when it
    // restarts after a stall during which the SPU issued the barrier.
    let none: &[Command] = &[];
    let held_barrier: &[Command] = &[(Spu, 1, Plain, &[Miss]), (Spu, 1, TagBarrier, &[Hit])];
    for (case, ahead, miss) in [
        ("behind a faulted element", none, 8),
        ("behind a held element", held_barrier, 1),
    ] {
        let (mut q, _) = queue(ahead);
        let element = request((Spu, 1, Plain, &[])).without_slot();
        q.enqueue(DmaCompletion::new(element, GuestTicks::new(8)), None);
        q.enqueue_invalid(GuestTicks::new(9), A, refused(MFC_GET, 1, UNALIGNED));
        let due = drain(&mut q, &[miss]);
        let raised: Vec<_> = due.raised.iter().map(|r| r.command.error).collect();
        assert_eq!((raised, ticks(&due)), (vec![PAGE_FAULT], vec![]), "{case}");
        assert!(!q.suspended(A), "{case}");
    }
}

/// [CBEA p:65 s:7.8] the getllar, putllc and putlluc commands do not wait for the other commands of the queue and have no tag.
#[test]
fn a_faulted_immediate_atomic_holds_no_command_and_no_tag() {
    for (word, held) in [
        (MFC_GETLLAR, false),
        (MFC_PUTLLC, false),
        (MFC_PUTLLUC, false),
        (MFC_PUTQLLUC, true),
    ] {
        let mut q = DmaQueue::new();
        q.enqueue_invalid(GuestTicks::new(1), A, refused(word, 1, PAGE_FAULT));
        assert_eq!(
            q.issuer_view(A),
            (1, if held { 1 << 1 } else { 0 }),
            "{word:#x}"
        );
        let later = [Fence, QueueBarrier].map(|ordering| request((Spu, 1, ordering, &[])));
        for r in later {
            let floor = q.ordering_floor(&r).raw();
            assert_eq!(floor, u64::from(held), "{word:#x} {:?}", r.ordering());
        }
        for r in later {
            q.enqueue(DmaCompletion::new(r, GuestTicks::new(2)), None);
        }
        let completed = drain(&mut q, &[]).completions.len();
        assert_eq!(completed, if held { 0 } else { 2 }, "{word:#x}");
    }
}

/// [CBEA p:62 s:7.7] a later command of the tag group starts only after the storage control command completes.
/// [CBEA p:69 s:7.9] a barrier orders the later commands of its tag group after the commands ahead of the barrier only.
#[test]
fn a_faulted_storage_control_command_holds_its_tag_group_and_a_faulted_putb_does_not() {
    for (word, completed, barriers) in [
        (MFC_PUTB, &[2, 3][..], (0, false)),
        (MFC_SDCRZ, &[3][..], (1 << 1, false)),
    ] {
        let mut q = DmaQueue::new();
        let first = request((Spu, 1, TagBarrier, &[])).with_command_word(word);
        let later = [1, 2].map(|tag| request((Spu, tag, Plain, &[])));
        for (tick, r) in (1..).zip([first, later[0], later[1]]) {
            q.enqueue(DmaCompletion::new(r, GuestTicks::new(tick)), None);
        }
        let due = drain(&mut q, &[1]);
        assert_eq!(due.raised.len(), 1, "{word:#x}");
        assert_eq!(ticks(&due), completed, "{word:#x}");
        assert_eq!(q.issuer_barriers(A), barriers, "{word:#x}");
        assert_eq!(q.next_event_time(), None, "{word:#x}");
    }
}

/// [CBEA p:59 s:7.4] the elements of a list start and issue in sequence, and have an order among themselves.
#[test]
fn a_list_element_waits_for_the_one_ahead_of_it_and_a_later_command_does_not() {
    let element = || request((Spu, 1, Plain, &[])).without_slot();
    let floors = |q: &DmaQueue| {
        [Spu, Proxy].map(|queue| q.list_floor(&request((queue, 1, Plain, &[]))).raw())
    };
    let open = || {
        let mut q = DmaQueue::new();
        q.enqueue(DmaCompletion::new(element(), GuestTicks::new(50)), None);
        q
    };
    assert_eq!(floors(&open()), [50, 0], "the next element of the list");
    // Each of these entries ends the list or its segment.
    for r in [request((Spu, 1, Plain, &[])), element().with_stall_notify()] {
        let mut q = open();
        q.enqueue(DmaCompletion::new(r, GuestTicks::new(50)), None);
        assert_eq!(floors(&q), [0, 0], "behind {r:?}");
    }
    let mut q = open();
    let bad = refused(MFC_GET, 1, MfcCommandError::SizeUnaligned(3));
    q.enqueue_invalid(GuestTicks::new(50), A, bad);
    assert_eq!(floors(&q), [0, 0], "behind a refused element");
    let mut q = open();
    q.enqueue_invalid(GuestTicks::new(50), UnitId::new(2), bad);
    assert_eq!(floors(&q), [50, 0], "another unit's refused command");
}

#[test]
fn a_faulted_barrier_is_no_barrier_for_a_new_list_and_a_held_one_is() {
    type Barriers = (u32, bool);
    // (commands, barriers before the drain, barriers after it).
    let rows: [(&[Command], Barriers, Barriers); 3] = [
        (
            &[(Spu, 1, TagBarrier, &[Miss, Hit])],
            (2, false),
            (0, false),
        ),
        (
            &[(Spu, 1, Plain, &[Miss]), (Spu, 1, TagBarrier, &[Hit])],
            (2, false),
            (2, false),
        ),
        (
            &[(Spu, 1, Plain, &[Miss]), (Spu, 2, QueueBarrier, &[Hit])],
            (0, true),
            (0, true),
        ),
    ];
    for (commands, before, after) in rows {
        let (mut q, misses) = queue(commands);
        assert_eq!(q.issuer_barriers(A), before, "{commands:?}");
        drain(&mut q, &misses);
        assert_eq!(q.issuer_barriers(A), after, "{commands:?}");
    }
    let (mut q, misses) = queue(&[(Spu, 1, Plain, &[Miss])]);
    let putb = refused(MFC_PUTB, 1, MfcCommandError::SizeUnaligned(3));
    q.enqueue_invalid(GuestTicks::new(2), A, putb);
    drain(&mut q, &misses);
    assert_eq!(q.issuer_barriers(A), (2, false), "a held refused putb");
}

#[test]
fn the_stall_and_the_ordering_of_a_refused_command_move_the_sync_partial() {
    // The share of the second command alone: the partial of the drained
    // queue, less the share of the first command.
    let second = |first: Part, ordering| {
        let commands: [Command; 2] = [(Spu, 1, Plain, &[Hit]), (Spu, 2, ordering, &[Miss])];
        let (mut q, mut misses) = queue(&commands);
        let (mut alone, _) = queue(&commands[..1]);
        if first == Miss {
            misses.push(1);
        }
        drain(&mut q, &misses);
        drain(&mut alone, &misses);
        q.sync_partial().wrapping_sub(alone.sync_partial())
    };
    let (raised, stalled) = (second(Hit, Plain), second(Miss, Plain));
    assert_ne!(raised, stalled, "the stall");
    assert_ne!(raised, second(Hit, Fence), "the ordering");
}

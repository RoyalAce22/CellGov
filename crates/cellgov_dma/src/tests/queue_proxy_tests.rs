//! The two command queues of one MFC share the completion queue, and each
//! keeps its own slots, tag groups and ordering.

use super::*;
use crate::request::DmaDirection;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::MfcTagId;

const A: UnitId = UnitId::new(1);
const B: UnitId = UnitId::new(2);

fn command(queue: MfcQueue, tag: u8, ordering: MfcOrdering) -> DmaRequest {
    let range = ByteRange::new(GuestAddr::new(0x1000), 0x10).unwrap();
    let request = DmaRequest::new(DmaDirection::Get, range, range, A)
        .unwrap()
        .with_tag_id(MfcTagId::new(tag).unwrap())
        .with_ordering(ordering);
    match queue {
        MfcQueue::Spu => request,
        MfcQueue::Proxy => request.with_proxy_queue(),
    }
}

fn queue(commands: &[(DmaRequest, u64)]) -> DmaQueue {
    let mut q = DmaQueue::new();
    for &(request, time) in commands {
        q.enqueue(DmaCompletion::new(request, GuestTicks::new(time)), None);
    }
    q
}

/// [CBEA p:79 s:8.1.3] the tags of the two queues are independent.
/// [CBE-Handbook p:514 s:19.2.5.2] the MFC checks the tag-group dependencies of the two queues separately.
#[test]
fn a_command_holds_a_slot_a_tag_and_an_order_in_its_own_queue_only() {
    use MfcOrdering::{Fence, None as Plain, QueueBarrier, TagBarrier};
    for (own, other) in [
        (MfcQueue::Spu, MfcQueue::Proxy),
        (MfcQueue::Proxy, MfcQueue::Spu),
    ] {
        let q = queue(&[(command(own, 1, Plain), 100), (command(own, 3, Plain), 200)]);
        let view = |queue| match queue {
            MfcQueue::Spu => q.issuer_view(A),
            MfcQueue::Proxy => q.proxy_view(A),
        };
        assert_eq!(view(own), (2, 0b1010), "{own:?}");
        assert_eq!(view(other), (0, 0), "{own:?}");

        for (ordering, floor) in [(Fence, 100), (TagBarrier, 100), (QueueBarrier, 200)] {
            let after = |queue| q.ordering_floor(&command(queue, 1, ordering)).raw();
            assert_eq!(
                (after(own), after(other)),
                (floor, 0),
                "{own:?} {ordering:?}"
            );
        }

        for (barrier, floor) in [(TagBarrier, 100), (QueueBarrier, 300)] {
            let held = queue(&[
                (command(own, 1, Plain), 100),
                (command(own, 1, barrier), 300),
            ]);
            let after = |queue| held.ordering_floor(&command(queue, 1, Plain)).raw();
            assert_eq!(
                (after(own), after(other)),
                (floor, 0),
                "{own:?} {barrier:?}"
            );
            let barriers = match (own, barrier) {
                (MfcQueue::Proxy, _) => (0, false),
                (MfcQueue::Spu, TagBarrier) => (0b10, false),
                (MfcQueue::Spu, _) => (0, true),
            };
            assert_eq!(held.issuer_barriers(A), barriers, "{own:?} {barrier:?}");
        }
    }
}

/// [CBEA p:227 s:15.10] a command error suspends the operations of both MFC command queues.
/// [CBE-Handbook p:514 s:19.2.5.2] the MFC checks the tag-group dependencies of the two queues separately.
#[test]
fn a_refused_proxy_command_stays_in_its_queue_and_suspends_both() {
    let refused = |proxy: bool| {
        let first = if proxy {
            MfcQueue::Proxy
        } else {
            MfcQueue::Spu
        };
        let mut q = queue(&[
            (command(first, 1, MfcOrdering::TagBarrier), 10),
            (command(MfcQueue::Spu, 2, MfcOrdering::None), 20),
        ]);
        let due = q.process_due_translating(GuestTicks::new(20), |_, _| {
            Some(MfcCommandError::IllegalOpcode(0x41))
        });
        assert_eq!((due.completions.len(), due.raised.len()), (0, 1));
        assert_eq!(q.sync_partial(), q.sync_partial_from_scratch());
        q
    };
    let (proxy, spu) = (refused(true), refused(false));
    assert_eq!(
        (proxy.proxy_view(A), proxy.issuer_view(A)),
        ((1, 0b10), (1, 0b100))
    );
    assert_eq!(
        (spu.proxy_view(A), spu.issuer_view(A)),
        ((0, 0), (2, 0b110))
    );
    assert_ne!(proxy.sync_partial(), spu.sync_partial());

    // The refused tag barrier orders the later commands of its own queue.
    for (q, own, other) in [
        (&proxy, MfcQueue::Proxy, MfcQueue::Spu),
        (&spu, MfcQueue::Spu, MfcQueue::Proxy),
    ] {
        let floor = |queue| {
            let fence = command(queue, 1, MfcOrdering::Fence);
            q.ordering_floor(&fence).raw()
        };
        assert_eq!((floor(own), floor(other)), (10, 0), "{own:?}");
    }
    assert_eq!(
        (proxy.issuer_barriers(A), spu.issuer_barriers(A)),
        ((0, false), (0b10, false))
    );
}

#[test]
fn an_issuer_is_idle_only_when_both_its_queues_are_empty() {
    assert!(DmaQueue::new().issuer_idle(A));
    for which in [MfcQueue::Spu, MfcQueue::Proxy] {
        // A list element without a slot is still a queued command.
        let element = command(which, 1, MfcOrdering::None).without_slot();
        let mut q = queue(&[(element, 10)]);
        assert_eq!(
            (q.issuer_idle(A), q.issuer_idle(B)),
            (false, true),
            "{which:?}"
        );
        q.process_due_translating(GuestTicks::new(10), |_, _| {
            Some(MfcCommandError::DataStorage { ea: 0x1000 })
        });
        assert!(!q.issuer_idle(A), "{which:?}, a refused command");
        let mut q = queue(&[(element, 10)]);
        assert_eq!(q.pop_due(GuestTicks::new(10)).len(), 1);
        assert!(q.issuer_idle(A), "{which:?}, a completed command");
    }
}

//! A transfer that a drain holds stays queued with its sequence, and the
//! drain ends before it.

use super::*;
use crate::command::{InvalidMfcCommand, MfcCommandError, MfcParameters};
use crate::request::{DmaDirection, DmaRequest};
use cellgov_mem::{ByteRange, GuestAddr};

const A: UnitId = UnitId::new(1);
const B: UnitId = UnitId::new(2);

fn put_at(time: u64, issuer: UnitId) -> DmaCompletion {
    let req = DmaRequest::new(
        DmaDirection::Put,
        ByteRange::new(GuestAddr::new(0x1000), 0x10).unwrap(),
        ByteRange::new(GuestAddr::new(0x9000 + time), 0x10).unwrap(),
        issuer,
    )
    .unwrap();
    DmaCompletion::new(req, GuestTicks::new(time))
}

#[test]
fn a_held_transfer_and_every_later_command_stay_queued_with_their_sequences() {
    let mut q = DmaQueue::new();
    q.enqueue(put_at(10, A), None);
    let held = q.enqueue(put_at(20, A), None);
    let later = q.enqueue(put_at(30, B), None);

    let due = q.process_due_reaching(GuestTicks::new(100), |c, _| {
        if c.completion_time() == GuestTicks::new(20) {
            TransferReach::Hold
        } else {
            TransferReach::Complete
        }
    });

    let completed: Vec<u64> = due
        .completions
        .iter()
        .map(|(c, _)| c.completion_time().raw())
        .collect();
    assert_eq!(completed, [10]);
    assert!(due.raised.is_empty());
    let queued: Vec<u64> = q.pending_sequenced().map(|(seq, _)| seq).collect();
    assert_eq!(queued, [held, later]);
    assert!(!q.suspended(A));
}

#[test]
fn a_held_transfer_leaves_a_later_invalid_command_unraised() {
    let mut q = DmaQueue::new();
    q.enqueue(put_at(10, A), None);
    let command = InvalidMfcCommand {
        word: 0x20,
        params: MfcParameters {
            lsa: 0x100,
            eah: 0,
            eal: 0x2000,
            size: 3,
            tag: 5,
        },
        error: MfcCommandError::SizeUnaligned(3),
    };
    q.enqueue_invalid(GuestTicks::new(20), B, command);

    let due = q.process_due_reaching(GuestTicks::new(100), |_, _| TransferReach::Hold);

    assert!(due.completions.is_empty());
    assert!(due.raised.is_empty(), "the drain ends before the command");
    assert!(!q.suspended(B));
    assert_eq!(q.len(), 2);
}

#[test]
fn an_issuer_drain_ends_at_its_held_transfer_and_a_second_drain_moves_nothing() {
    let mut q = DmaQueue::new();
    let other = q.enqueue(put_at(5, B), None);
    q.enqueue(put_at(10, A), None);
    let held = q.enqueue(put_at(20, A), None);
    let later = q.enqueue(put_at(30, A), None);
    let reach = |c: &DmaCompletion, _| {
        if c.completion_time() == GuestTicks::new(20) {
            TransferReach::Hold
        } else {
            TransferReach::Complete
        }
    };

    let first = q.process_issuer_reaching(A, reach);
    let second = q.process_issuer_reaching(A, reach);

    let completed: Vec<u64> = first
        .completions
        .iter()
        .map(|(c, _)| c.completion_time().raw())
        .collect();
    assert_eq!(completed, [10]);
    assert!(second.completions.is_empty() && second.raised.is_empty());
    let queued: Vec<u64> = q.pending_sequenced().map(|(seq, _)| seq).collect();
    assert_eq!(queued, [other, held, later]);
}

//! Timer-wake queue lifecycle, ordering, cancel index, and hash coverage.

use super::*;

fn tick(n: u64) -> GuestTicks {
    GuestTicks::new(n)
}

#[test]
fn new_queue_is_empty() {
    let q = TimerWakeQueue::new();
    assert!(q.is_empty());
    assert_eq!(q.len(), 0);
    assert_eq!(q.peek_deadline(), None);
}

#[test]
fn insert_and_pop_due() {
    let mut q = TimerWakeQueue::new();
    let unit = UnitId::new(3);
    q.insert(tick(100), unit, TimerWakeKind::Sleep);
    assert!(q.contains(unit));
    assert_eq!(q.peek_deadline(), Some(tick(100)));

    assert!(q.pop_due(tick(99)).is_empty());
    let due = q.pop_due(tick(100));
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].unit, unit);
    assert_eq!(due[0].kind, TimerWakeKind::Sleep);
    assert!(q.is_empty());
    assert!(!q.contains(unit));
}

#[test]
fn pop_due_drains_in_deadline_then_sequence_order() {
    let mut q = TimerWakeQueue::new();
    q.insert(tick(200), UnitId::new(1), TimerWakeKind::Sleep);
    q.insert(tick(100), UnitId::new(2), TimerWakeKind::Sleep);
    q.insert(tick(100), UnitId::new(3), TimerWakeKind::Sleep);

    let due = q.pop_due(tick(300));
    let units: Vec<u64> = due.iter().map(|w| w.unit.raw()).collect();
    // Equal deadlines drain in registration order (sequence tiebreak).
    assert_eq!(units, vec![2, 3, 1]);
}

#[test]
fn pop_due_leaves_later_deadlines() {
    let mut q = TimerWakeQueue::new();
    q.insert(tick(100), UnitId::new(1), TimerWakeKind::Sleep);
    q.insert(tick(200), UnitId::new(2), TimerWakeKind::Sleep);

    let due = q.pop_due(tick(150));
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].unit, UnitId::new(1));
    assert_eq!(q.len(), 1);
    assert_eq!(q.peek_deadline(), Some(tick(200)));
    assert!(q.contains(UnitId::new(2)));
}

#[test]
fn pop_due_at_u64_max_drains_everything() {
    let mut q = TimerWakeQueue::new();
    q.insert(tick(u64::MAX), UnitId::new(1), TimerWakeKind::Sleep);
    q.insert(tick(5), UnitId::new(2), TimerWakeKind::Sleep);
    let due = q.pop_due(tick(u64::MAX));
    assert_eq!(due.len(), 2);
    assert!(q.is_empty());
}

#[test]
fn cancel_removes_pending_wake() {
    let mut q = TimerWakeQueue::new();
    let unit = UnitId::new(7);
    q.insert(tick(100), unit, TimerWakeKind::Sleep);
    assert!(q.cancel(unit));
    assert!(q.is_empty());
    assert!(!q.contains(unit));
    assert!(q.pop_due(tick(1000)).is_empty());
}

#[test]
fn cancel_without_entry_returns_false() {
    let mut q = TimerWakeQueue::new();
    assert!(!q.cancel(UnitId::new(9)));
    q.insert(tick(1), UnitId::new(1), TimerWakeKind::Sleep);
    assert!(!q.cancel(UnitId::new(2)));
    assert_eq!(q.len(), 1);
}

#[test]
fn only_a_wake_of_another_kind_ends_a_queue_of_decrementers() {
    let mut q = TimerWakeQueue::new();
    assert!(q.holds_only_decrementers());
    q.insert(tick(1), UnitId::new(1), TimerWakeKind::Decrementer);
    assert!(q.holds_only_decrementers());
    q.insert(tick(2), UnitId::new(2), TimerWakeKind::UnitEvent);
    assert!(!q.holds_only_decrementers());
    q.cancel(UnitId::new(2));
    assert!(q.holds_only_decrementers());
}

#[test]
fn cancel_is_idempotent() {
    let mut q = TimerWakeQueue::new();
    let unit = UnitId::new(4);
    q.insert(tick(50), unit, TimerWakeKind::Sleep);
    assert!(q.cancel(unit));
    assert!(!q.cancel(unit));
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "already has a pending wake")]
fn insert_duplicate_unit_panics_in_debug_builds() {
    let mut q = TimerWakeQueue::new();
    let unit = UnitId::new(1);
    q.insert(tick(10), unit, TimerWakeKind::Sleep);
    q.insert(tick(20), unit, TimerWakeKind::Sleep);
}

#[cfg(not(debug_assertions))]
#[test]
fn insert_duplicate_unit_supersedes_in_release_builds() {
    let mut q = TimerWakeQueue::new();
    let unit = UnitId::new(1);
    q.insert(tick(10), unit, TimerWakeKind::Sleep);
    q.insert(tick(20), unit, TimerWakeKind::Sleep);
    assert_eq!(q.len(), 1, "prior entry must be cancelled, not orphaned");
    assert_eq!(q.peek_deadline(), Some(tick(20)));
    assert_eq!(q.displacement_count(), 1);
    let due = q.pop_due(tick(20));
    assert_eq!(due.len(), 1);
    assert!(q.is_empty());
}

#[test]
fn sequence_survives_drain_so_later_inserts_stay_ordered() {
    let mut q = TimerWakeQueue::new();
    q.insert(tick(100), UnitId::new(1), TimerWakeKind::Sleep);
    q.pop_due(tick(100));
    // Same deadline as a hypothetical stale key; the monotonic
    // sequence keeps the new entry distinct.
    q.insert(tick(100), UnitId::new(2), TimerWakeKind::Sleep);
    let due = q.pop_due(tick(100));
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].unit, UnitId::new(2));
}

#[test]
fn sync_partial_is_deterministic() {
    let mut a = TimerWakeQueue::new();
    let mut b = TimerWakeQueue::new();
    a.insert(tick(100), UnitId::new(1), TimerWakeKind::Sleep);
    b.insert(tick(100), UnitId::new(1), TimerWakeKind::Sleep);
    assert_eq!(a.sync_partial(), b.sync_partial());
}

#[test]
fn sync_partial_covers_deadline_unit_and_count() {
    let mut base = TimerWakeQueue::new();
    base.insert(tick(100), UnitId::new(1), TimerWakeKind::Sleep);
    let base_hash = base.sync_partial();

    let empty = TimerWakeQueue::new();
    assert_ne!(empty.sync_partial(), base_hash);

    let mut other_deadline = TimerWakeQueue::new();
    other_deadline.insert(tick(200), UnitId::new(1), TimerWakeKind::Sleep);
    assert_ne!(other_deadline.sync_partial(), base_hash);

    let mut other_unit = TimerWakeQueue::new();
    other_unit.insert(tick(100), UnitId::new(2), TimerWakeKind::Sleep);
    assert_ne!(other_unit.sync_partial(), base_hash);

    let mut two = TimerWakeQueue::new();
    two.insert(tick(100), UnitId::new(1), TimerWakeKind::Sleep);
    two.insert(tick(300), UnitId::new(2), TimerWakeKind::Sleep);
    assert_ne!(two.sync_partial(), base_hash);
}

#[test]
fn sync_partial_covers_sequence_history() {
    // The sequence number is the lane object of each wake.
    //
    // Fire order among equal deadlines depends on the sequence, so two
    // histories that reach one (deadline, unit) set hash differently.
    let mut fresh = TimerWakeQueue::new();
    fresh.insert(tick(100), UnitId::new(1), TimerWakeKind::Sleep);

    let mut churned = TimerWakeQueue::new();
    churned.insert(tick(50), UnitId::new(9), TimerWakeKind::Sleep);
    churned.cancel(UnitId::new(9));
    churned.insert(tick(100), UnitId::new(1), TimerWakeKind::Sleep);

    assert_ne!(fresh.sync_partial(), churned.sync_partial());
}

#[test]
fn sync_partial_stable_after_cancel_roundtrip_from_empty() {
    let mut q = TimerWakeQueue::new();
    let h_empty = q.sync_partial();
    q.insert(tick(100), UnitId::new(1), TimerWakeKind::Sleep);
    assert_ne!(q.sync_partial(), h_empty);
    // The hash covers live entries. The sequence counter can advance while the hash returns to empty.
    q.cancel(UnitId::new(1));
    assert_eq!(q.sync_partial(), h_empty);
}

#[test]
fn sync_partial_distinguishes_wake_kind_and_block_reason() {
    let entries = [
        TimerWakeKind::Sleep,
        TimerWakeKind::SyncWait(Lv2BlockReason::Semaphore { id: 5 }),
        TimerWakeKind::SyncWait(Lv2BlockReason::Mutex { id: 5 }),
        TimerWakeKind::SyncWait(Lv2BlockReason::Semaphore { id: 6 }),
    ];
    let hashes: Vec<u128> = entries
        .iter()
        .map(|kind| {
            let mut q = TimerWakeQueue::new();
            q.insert(tick(100), UnitId::new(1), *kind);
            q.sync_partial()
        })
        .collect();
    for (i, a) in hashes.iter().enumerate() {
        for (j, b) in hashes.iter().enumerate() {
            if i != j {
                assert_ne!(
                    a, b,
                    "kinds {:?} and {:?} must hash differently",
                    entries[i], entries[j]
                );
            }
        }
    }
}

#[test]
fn sync_partial_wire_format_golden() {
    // Literal pin over both kind tags and every block reason except
    // `Uart` and `UsbdEvent`.
    //
    // The literal comes from the SplitMix64 key stream of the sync-state
    // lanes, computed outside the crate.
    let mut q = TimerWakeQueue::new();
    q.insert(tick(1_000_000), UnitId::new(0), TimerWakeKind::Sleep);
    q.insert(
        tick(15_000_000_000),
        UnitId::new(3),
        TimerWakeKind::SyncWait(Lv2BlockReason::ThreadGroupJoin { group_id: 2 }),
    );
    q.insert(
        tick(1_000_000),
        UnitId::new(7),
        TimerWakeKind::SyncWait(Lv2BlockReason::PpuThreadJoin { target: 0x1_0000 }),
    );
    q.insert(
        tick(2_000_000),
        UnitId::new(8),
        TimerWakeKind::SyncWait(Lv2BlockReason::LwMutex { id: 5 }),
    );
    q.insert(
        tick(3_000_000),
        UnitId::new(9),
        TimerWakeKind::SyncWait(Lv2BlockReason::Mutex { id: 6 }),
    );
    q.insert(
        tick(4_000_000),
        UnitId::new(10),
        TimerWakeKind::SyncWait(Lv2BlockReason::Semaphore { id: 7 }),
    );
    q.insert(
        tick(5_000_000),
        UnitId::new(11),
        TimerWakeKind::SyncWait(Lv2BlockReason::EventQueue { id: 8 }),
    );
    q.insert(
        tick(6_000_000),
        UnitId::new(12),
        TimerWakeKind::SyncWait(Lv2BlockReason::EventFlag { id: 9 }),
    );
    q.insert(
        tick(7_000_000),
        UnitId::new(13),
        TimerWakeKind::SyncWait(Lv2BlockReason::Cond {
            id: 22,
            mutex_id: 21,
            mutex_kind: cellgov_lv2::CondMutexKind::Mutex,
        }),
    );
    assert_eq!(q.sync_partial(), 0x70bd_ca4e_762d_f0f8_c2af_d3cb_294f_07ba);
}

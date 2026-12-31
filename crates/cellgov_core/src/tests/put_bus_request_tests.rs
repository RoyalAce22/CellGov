//! A put from local store, queued as its bus requests, and a transfer in
//! several ranges of main storage.

use super::{queue_transfer, queue_transfer_parts};
use crate::commit::tests::{step_with, CommitTestBed, DummyUnit};
use cellgov_dma::{
    DmaDirection, DmaLatencyModel, DmaQueue, DmaRequest, FixedLatency, MfcOrdering, TransferReach,
};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::YieldReason;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::MfcTagId;
use cellgov_time::GuestTicks;

fn put(len: u64) -> DmaRequest {
    let range = |at| ByteRange::new(GuestAddr::new(at), len).expect("range fits");
    DmaRequest::new(
        DmaDirection::Put,
        range(0x1000),
        range(0x10_0000),
        UnitId::new(1),
    )
    .expect("equal lengths")
    .with_local_store_source()
}

/// Every queued transfer's completion time, its length, and whether it
/// holds a slot, in queue order.
fn queued(queue: &DmaQueue) -> Vec<(u64, u64, bool)> {
    let mut entries: Vec<_> = queue.pending_sequenced().collect();
    entries.sort_by_key(|&(seq, _)| seq);
    entries
        .into_iter()
        .map(|(_, c)| {
            (
                c.completion_time().raw(),
                c.request().length(),
                c.request().holds_slot(),
            )
        })
        .collect()
}

#[test]
fn a_16_kb_put_reads_its_lines_across_its_time() {
    let latency = FixedLatency::new(1280);
    let now = GuestTicks::new(100);
    let whole = put(0x4000);
    let mut in_one_range = DmaQueue::new();
    queue_transfer(&mut in_one_range, &latency, now, &whole, None);
    let mut in_pages = DmaQueue::new();
    queue_transfer_parts(&mut in_pages, &latency, now, &whole, &pages(whole));
    // The main storage of each line: in the one range, or in the two of `pages`.
    let straight: Vec<u64> = (0..128).map(|k| 0x10_0000 + 128 * k).collect();
    let paged: Vec<u64> = (0..32)
        .map(|k| 0x9_0000 + 128 * k)
        .chain((0..96).map(|k| 0x5_0000 + 128 * k))
        .collect();
    for (queue, lines) in [(in_one_range, straight), (in_pages, paged)] {
        let parts = queued(&queue);
        assert_eq!(parts.len(), 128);
        for (k, &(at, len, slot)) in parts.iter().enumerate() {
            // Line k ends 128 * (k + 1) bytes in: 1280 * (k + 1) / 128 ticks.
            assert_eq!((at, len, slot), (100 + 10 * (k as u64 + 1), 128, k == 127));
        }
        assert_eq!(destinations(&queue), lines);
    }
}

/// Every queued transfer's destination, in queue order.
fn destinations(queue: &DmaQueue) -> Vec<u64> {
    let mut entries: Vec<_> = queue.pending_sequenced().collect();
    entries.sort_by_key(|&(seq, _)| seq);
    entries
        .into_iter()
        .map(|(_, c)| c.request().destination().start().raw())
        .collect()
}

/// The parts of a transfer of 0x4000 bytes in two ranges of main storage.
fn pages(whole: DmaRequest) -> Vec<DmaRequest> {
    let range = |at, len| ByteRange::new(GuestAddr::new(at), len).expect("range fits");
    whole
        .placed_in(&[range(0x9_0000, 0x1000), range(0x5_0000, 0x3000)])
        .expect("the ranges add up")
}

#[test]
fn the_parts_of_a_get_land_together_at_the_end_of_its_time() {
    let mut queue = DmaQueue::new();
    let latency = FixedLatency::new(1280);
    let range = |at| ByteRange::new(GuestAddr::new(at), 0x4000).expect("range fits");
    let get = DmaRequest::new(
        DmaDirection::Get,
        range(0x10_0000),
        range(0x1000),
        UnitId::new(1),
    )
    .expect("equal lengths");
    let now = GuestTicks::new(100);
    queue_transfer_parts(&mut queue, &latency, now, &get, &pages(get));
    assert_eq!(
        queued(&queue),
        [(1380, 0x1000, false), (1380, 0x3000, true)]
    );
}

#[test]
fn a_put_of_one_line_or_less_stays_whole() {
    let mut queue = DmaQueue::new();
    let latency = FixedLatency::new(1280);
    // 0x40 bytes past a line: as bus requests it would be two parts.
    let range = |at| ByteRange::new(GuestAddr::new(at), 0x80).expect("range fits");
    let off_line = DmaRequest::new(
        DmaDirection::Put,
        range(0x1000),
        range(0x10_0040),
        UnitId::new(1),
    )
    .expect("equal lengths")
    .with_local_store_source();
    queue_transfer(&mut queue, &latency, GuestTicks::new(0), &off_line, None);
    assert_eq!(queued(&queue), [(1280, 0x80, true)]);
}

/// A transfer takes one tick per byte.
struct ByLength;

impl DmaLatencyModel for ByLength {
    fn completion_time(&self, req: &DmaRequest, now: GuestTicks, _queued: &DmaQueue) -> GuestTicks {
        GuestTicks::new(now.raw() + req.length())
    }
}

#[test]
fn a_split_tag_barrier_holds_later_commands_behind_the_commands_before_it() {
    let mut queue = DmaQueue::new();
    let tag = MfcTagId::new(1).expect("tag 1");
    let tagged = |len| put(len).with_tag_id(tag);
    let now = GuestTicks::new(0);
    queue_transfer(&mut queue, &ByLength, now, &tagged(0x10), None);
    let barrier = tagged(0x4000).with_ordering(MfcOrdering::TagBarrier);
    queue_transfer(&mut queue, &ByLength, now, &barrier, None);
    queue_transfer(&mut queue, &ByLength, now, &tagged(0x10), None);
    let times: Vec<u64> = queued(&queue).iter().map(|&(at, _, _)| at).collect();
    assert_eq!(times.len(), 1 + 128 + 1);
    assert_eq!(
        times[1..129].last(),
        Some(&0x4000),
        "the putb ends on its own time"
    );
    assert_eq!(
        times.last(),
        Some(&0x10),
        "the later put waits only for the first"
    );
}

#[test]
fn a_batch_queues_the_parts_of_a_transfer_in_the_time_of_the_whole_transfer() {
    let slot_put = put(0x4000).with_tag_id(MfcTagId::new(1).expect("tag 1"));
    let inline_put = DmaRequest::new(
        DmaDirection::Put,
        slot_put.source(),
        slot_put.destination(),
        UnitId::new(0),
    )
    .expect("equal lengths");
    let get = DmaRequest::new(
        DmaDirection::Get,
        slot_put.destination(),
        slot_put.source(),
        UnitId::new(0),
    )
    .expect("equal lengths");
    let bytes: Vec<u8> = (0..0x4000u32).map(|at| (at >> 8) as u8).collect();
    // The time and the length of each queued part, and whether it holds the
    // slot. A transfer takes one tick for each byte.
    let ends: Vec<_> = (1..=128u64).map(|k| (128 * k, 128, k == 128)).collect();
    let together = vec![(0x4000, 0x1000, false), (0x4000, 0x3000, true)];
    let rows = [
        (slot_put, None, ends),
        (inline_put, Some(bytes), together.clone()),
        (get, None, together),
    ];
    for (whole, bytes, expected) in rows {
        let mut bed = CommitTestBed::new(8);
        bed.latency = Box::new(ByLength);
        bed.units.register_with(DummyUnit::runnable);
        bed.units.register_with(DummyUnit::runnable);
        let mut at = 0;
        let mut effects = Vec::new();
        for request in pages(whole) {
            let len = request.length() as usize;
            let payload = bytes.as_ref().map(|bytes| bytes[at..at + len].to_vec());
            effects.push(Effect::DmaEnqueue { request, payload });
            at += len;
        }
        // A command after the parts is no part of the transfer.
        let next = DmaRequest::new(
            get.direction(),
            get.source(),
            get.destination(),
            whole.issuer(),
        )
        .expect("equal lengths");
        effects.push(Effect::DmaEnqueue {
            request: next,
            payload: None,
        });
        let (result, effects) = step_with(YieldReason::BudgetExhausted, effects);
        bed.process(&result, &effects).expect("the batch commits");

        let mut entries = queued(&bed.dma_queue);
        assert_eq!(entries.pop(), Some((0x4000, 0x4000, true)), "{whole:?}");
        assert_eq!(entries, expected, "{whole:?}");
        let mut landed = Vec::new();
        let end = GuestTicks::new(u64::MAX);
        let drained = bed
            .dma_queue
            .process_due_reaching(end, |_, _| TransferReach::Complete);
        for (entry, payload) in drained.completions {
            assert!(!entry.request().part_follows(), "{entry:?}");
            landed.extend(payload.into_iter().flatten());
        }
        assert_eq!(landed, bytes.unwrap_or_default(), "{whole:?}");
    }
}

#[test]
fn a_put_with_its_bytes_inline_stays_whole() {
    let mut queue = DmaQueue::new();
    let latency = FixedLatency::new(1280);
    queue_transfer(
        &mut queue,
        &latency,
        GuestTicks::new(0),
        &put(0x200),
        Some(vec![0; 0x200]),
    );
    assert_eq!(queued(&queue), [(1280, 0x200, true)]);
}

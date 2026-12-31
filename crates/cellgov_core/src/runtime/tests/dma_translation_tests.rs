//! A transfer's effective address translates when the queue reaches the
//! transfer. The enqueue checks no address.
//!
//! [CBEA p:118 s:9.1.6] the address's validity is checked asynchronous to the instruction stream, during the transfer.

use cellgov_dma::{DmaDirection, DmaQueue, DmaRequest, MeasuredMfcLatency, MfcCommandError};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize};
use cellgov_ps3_abi::hw::ppu::CELL_EA_LIMIT;
use cellgov_ps3_abi::hw::spu::{MfcTagId, MFC_GETL};
use cellgov_time::{Budget, GuestTicks};

use crate::commit::queue_transfer;
use crate::runtime::state::Runtime;

const LEN: u64 = 4;

/// Where a test maps a region after the unit queues its put.
const LATE: u64 = 0x2000;

fn range(addr: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), LEN).expect("a 4-byte range")
}

/// Puts `len` bytes, carried inline, to each address in turn, one per
/// step, then finishes.
#[derive(Clone)]
struct Putter {
    id: UnitId,
    destinations: Vec<u64>,
    len: u64,
    steps: usize,
}

impl ExecutionUnit for Putter {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        if self.steps > self.destinations.len() {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let yield_reason = match self.destinations.get(self.steps) {
            Some(&dst) => {
                let span = |addr| ByteRange::new(GuestAddr::new(addr), self.len).expect("fits");
                let request = DmaRequest::new(DmaDirection::Put, span(0), span(dst), self.id)
                    .expect("equal-length ends");
                effects.push(Effect::DmaEnqueue {
                    request,
                    payload: Some(vec![0xA5; self.len as usize]),
                });
                YieldReason::DmaSubmitted
            }
            None => YieldReason::Finished,
        };
        self.steps += 1;
        ExecutionStepResult::spent(yield_reason, budget)
    }

    fn snapshot(&self) {}
}

fn runtime_putting(destinations: Vec<u64>) -> Runtime {
    runtime_putting_len(destinations, LEN)
}

fn runtime_putting_len(destinations: Vec<u64>, len: u64) -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(0x100), Budget::new(4), 100);
    rt.registry_mut().register_with(|id| Putter {
        id,
        destinations,
        len,
        steps: 0,
    });
    rt
}

fn run_out(rt: &mut Runtime) {
    while let Ok(mut step) = rt.step() {
        rt.commit_step(&mut step)
            .expect("no step of this workload refuses its commit");
    }
    rt.drain_pending_dma();
}

#[test]
fn a_put_into_an_empty_segment_is_a_segment_fault_and_one_to_an_unbacked_or_read_only_page_a_storage_fault(
) {
    const READ_ONLY: u64 = 0x10000;
    const EMPTY_SEGMENT: u64 = 0x2000_0000;
    // A put past the space or into an effective segment that holds no region
    // is a segment fault, as the `spu_ea_bound` console capture shows for an
    // SPU thread. A put to an unbacked page of a segment that holds a region
    // is a storage fault (`spu_mfc_segment_edges`), and so is one to a
    // region the put may not write.
    //
    // [CBEA p:120 s:9.1.7] a segment fault raises the MFC data-segment interrupt; a mapping fault or a protection violation raises the MFC data-storage interrupt.
    for (dst, want) in [
        (
            CELL_EA_LIMIT - 1,
            MfcCommandError::DataSegment {
                ea: CELL_EA_LIMIT - 1,
            },
        ),
        (
            EMPTY_SEGMENT,
            MfcCommandError::DataSegment { ea: EMPTY_SEGMENT },
        ),
        (0x1000, MfcCommandError::DataStorage { ea: 0x1000 }),
        (READ_ONLY, MfcCommandError::DataStorage { ea: READ_ONLY }),
    ] {
        let mut rt = runtime_putting(vec![dst]);
        rt.memory_mut()
            .install_region_with_access(
                READ_ONLY,
                0x10000,
                "read-only",
                PageSize::Page64K,
                cellgov_mem::RegionAccess::ReservedZeroReadable,
            )
            .expect("clear of the base region");
        run_out(&mut rt);
        let exception = rt.take_mfc_exception().expect("the queue raised the put");
        assert_eq!(exception.command.error, want, "put to 0x{dst:x}");
        assert_eq!(exception.command.params.ea(), dst);
        assert_eq!(exception.command.params.size, LEN as u32);
    }
}

#[test]
fn an_address_mapped_before_the_queue_reaches_the_put_translates() {
    let mut rt = runtime_putting(vec![LATE]);
    let mut step = rt.step().expect("the putter runs");
    rt.commit_step(&mut step).expect("the enqueue is accepted");
    assert_eq!(rt.dma_queue().len(), 1, "the put is still queued");
    rt.memory_mut()
        .install_region(LATE, 0x100, "late", PageSize::Page64K)
        .expect("nothing maps it yet");
    run_out(&mut rt);
    assert_eq!(rt.take_mfc_exception(), None);
    assert_eq!(
        rt.memory()
            .read(range(LATE))
            .map(std::borrow::Cow::into_owned),
        Some(vec![0xA5; LEN as usize])
    );
}

/// [CBE-Handbook p:117 s:4.3.7.1] the MFC serves hits while one translation fault is outstanding, and stalls each command that misses.
#[test]
fn after_a_raised_put_the_puts_that_translate_land_and_a_second_fault_raises_nothing() {
    let mut rt = runtime_putting(vec![0x1000, 0x40, 0x1400, 0x80]);
    // The host slot keeps only the first exception, so the test reads each
    // one as its drain raises it.
    let mut raised = Vec::new();
    for _ in 0..5 {
        let Ok(mut step) = rt.step() else { break };
        rt.commit_step(&mut step).expect("the enqueue is accepted");
        raised.extend(rt.take_mfc_exception().map(|e| e.command.params.ea()));
    }
    let due = rt.drain_dma_queue(GuestTicks::new(u64::MAX), None);
    raised.extend(due.raised.iter().map(|r| r.command.params.ea()));
    rt.land_processed_dma(due);
    assert_eq!(raised, [0x1000]);
    for landed in [0x40, 0x80] {
        assert_eq!(
            rt.memory()
                .read(range(landed))
                .map(std::borrow::Cow::into_owned),
            Some(vec![0xA5; LEN as usize]),
            "the put to 0x{landed:x}"
        );
    }
    assert_eq!(rt.dma_queue().len(), 2, "both faulted puts stay queued");
}

/// [CBEA p:59 s:7.4] the elements of a list start and issue in sequence, and have an order among themselves.
/// [CBEA p:226 s:15.9] only a command that depends on the faulted one waits for it.
#[test]
fn a_fault_in_a_list_that_ends_in_an_empty_element_holds_no_later_command() {
    // The length of the element that does not translate.
    const MISS: u64 = 0x4000;
    // The measured model alone times an element of no bytes ahead of the
    // element before it.
    let latency = MeasuredMfcLatency::new(10);
    let get = |tag, len| {
        let span = ByteRange::new(GuestAddr::new(0), len).expect("fits");
        DmaRequest::new(DmaDirection::Get, span, span, UnitId::new(1))
            .expect("equal-length ends")
            .with_tag_id(MfcTagId::new(tag).expect("in range"))
            .with_command_word(MFC_GETL)
    };
    let mut queue = DmaQueue::new();
    for request in [get(1, MISS).without_slot(), get(1, 0), get(2, 0x80)] {
        queue_transfer(&mut queue, &latency, GuestTicks::ZERO, &request, None);
    }
    let (mut landed, mut raised) = (Vec::new(), 0);
    // One drain for each event tick, as the runtime runs them.
    for _ in 0..3 {
        let Some(tick) = queue.next_event_time() else {
            break;
        };
        let due = queue.process_due_translating(tick, |c, _| {
            (c.length() == MISS).then_some(MfcCommandError::DataStorage { ea: 0 })
        });
        raised += due.raised.len();
        landed.extend(due.completions.iter().map(|(c, _)| c.length()));
    }
    assert_eq!((landed, raised), (vec![0x80], 1));
    assert_eq!(queue.len(), 2, "both elements of the list stay queued");
    assert_eq!(queue.next_event_time(), None);
}

#[test]
fn a_zero_byte_put_to_an_address_no_region_backs_completes() {
    // The `spu_mfc_empty_transfers` capture shows that a put of no bytes
    // completes at an unmapped page and past the effective-address limit.
    //
    // [CBEA p:116 s:9.1.4 MFC Transfer Size or List Size Channel] Zero is a valid MFC transfer size.
    let mut rt = runtime_putting_len(vec![0x1000, CELL_EA_LIMIT + 1], 0);
    run_out(&mut rt);
    assert_eq!(rt.take_mfc_exception(), None);
    assert!(rt.dma_queue().is_empty());
}

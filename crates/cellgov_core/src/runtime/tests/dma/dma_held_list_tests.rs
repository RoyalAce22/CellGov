//! The runtime also lands the transfers that a held list queues, when the
//! commands that the queue reaches release the list.

use cellgov_dma::{
    DmaCompletion, DmaDirection, DmaRequest, InvalidMfcCommand, MfcCommandError, MfcOrdering,
    MfcParameters,
};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, MfcOrderingView, UnitStatus, YieldReason,
};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::spu::{MfcTagId, MFC_PUT};
use cellgov_time::{Budget, GuestTicks, InstructionCost};

use crate::runtime::state::Runtime;

const TAG: u8 = 1;
const HELD_DESTINATION: u64 = 0x80;

fn put(issuer: UnitId, destination: u64) -> DmaRequest {
    DmaRequest::new(
        DmaDirection::Put,
        ByteRange::new(GuestAddr::new(0x100), 4).expect("fits"),
        ByteRange::new(GuestAddr::new(destination), 4).expect("fits"),
        issuer,
    )
    .expect("equal lengths")
    .with_tag_id(MfcTagId::new(TAG).expect("in range"))
}

/// Holds one list, then starts it as one stall-and-notify element, which
/// holds no slot.
#[derive(Clone)]
struct HoldsList {
    id: UnitId,
    /// The tag groups that the list waits for.
    waits: fn(MfcOrderingView) -> u32,
    started: bool,
}

/// A fenced list, which waits until its tag group has no queued command.
fn fenced(id: UnitId) -> HoldsList {
    HoldsList {
        id,
        waits: |view| view.outstanding_tags,
        started: false,
    }
}

/// A list with no fence or barrier, which waits only for a tag barrier of
/// its tag group.
fn plain(id: UnitId) -> HoldsList {
    HoldsList {
        id,
        waits: |view| view.barrier_tags,
        started: false,
    }
}

impl ExecutionUnit for HoldsList {
    type Snapshot = bool;
    fn unit_id(&self) -> UnitId {
        self.id
    }
    fn status(&self) -> UnitStatus {
        UnitStatus::Finished
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        ExecutionStepResult::yielded(YieldReason::Finished, InstructionCost::new(1))
    }
    fn start_held_lists(&mut self, view: MfcOrderingView) -> Vec<Effect> {
        let bit = MfcTagId::new(TAG).expect("in range").status_bit();
        if self.started || (self.waits)(view) & bit != 0 {
            return Vec::new();
        }
        self.started = true;
        let request = put(self.id, HELD_DESTINATION)
            .with_stall_notify()
            .without_slot();
        vec![Effect::DmaEnqueue {
            request,
            payload: Some(vec![0x5A; 4]),
        }]
    }
    fn snapshot(&self) -> bool {
        self.started
    }
}

#[test]
fn the_exit_drain_lands_a_released_list_element_that_holds_no_slot() {
    let mut rt = Runtime::new(GuestMemory::new(0x200), Budget::new(4), 100);
    let id = rt.registry_mut().register_with(fenced);
    rt.dma_queue.enqueue(
        DmaCompletion::new(put(id, 0x40), GuestTicks::new(50)),
        Some(vec![0xA5; 4]),
    );
    let landed = rt.land_issuer_dma(id);
    assert_eq!(
        landed.len(),
        2,
        "the queued put and the list element it released both land"
    );
    assert!(
        rt.dma_queue.is_empty(),
        "no element of the released list stays queued past the exit"
    );
    assert_eq!(held_bytes(&rt), [0x5A; 4]);
}

/// The bytes at the destination of the held list.
fn held_bytes(rt: &Runtime) -> Vec<u8> {
    let range = ByteRange::new(GuestAddr::new(HELD_DESTINATION), 4).expect("fits");
    rt.memory.read(range).expect("in memory").into_owned()
}

/// [CBEA p:69 s:7.9] a barrier orders the later commands of its tag group after the commands ahead of the barrier, and not after the barrier itself.
#[test]
fn a_faulted_tag_barrier_releases_the_list_that_waits_for_it() {
    // The put to this address does not translate.
    const UNMAPPED: u64 = 0x1000;
    // With a fault of the proxy queue ahead of it, the putb stalls and
    // raises nothing.
    for behind_a_fault in [false, true] {
        for at_exit in [false, true] {
            let mut rt = Runtime::new(GuestMemory::new(0x200), Budget::new(4), 100);
            let id = rt.registry_mut().register_with(plain);
            let bytes = || Some(vec![0xA5; 4]);
            if behind_a_fault {
                let first = put(id, UNMAPPED).with_proxy_queue();
                rt.dma_queue
                    .enqueue(DmaCompletion::new(first, GuestTicks::new(40)), bytes());
                // The next drain then reaches a stalled command only.
                let raised = rt.drain_dma_queue(GuestTicks::new(40), None).raised;
                assert_eq!(raised.len(), 1);
            }
            let putb = put(id, UNMAPPED).with_ordering(MfcOrdering::TagBarrier);
            rt.dma_queue
                .enqueue(DmaCompletion::new(putb, GuestTicks::new(50)), bytes());
            if at_exit {
                rt.land_issuer_dma(id);
            } else {
                rt.drain_pending_dma();
            }
            let case = format!("behind a fault {behind_a_fault}, at exit {at_exit}");
            assert_eq!(held_bytes(&rt), [0x5A; 4], "{case}");
            // The host records the putb's fault only when the putb raised.
            let raised = rt.take_mfc_exception().is_some();
            assert_eq!(raised, !behind_a_fault, "{case}");
        }
    }
}

/// [CBEA p:227 s:15.10] a command error suspends the operations of both MFC command queues.
#[test]
fn a_suspended_queue_starts_no_held_list() {
    let mut rt = Runtime::new(GuestMemory::new(0x200), Budget::new(4), 100);
    let id = rt.registry_mut().register_with(fenced);
    rt.dma_queue.enqueue(
        DmaCompletion::new(put(id, 0x40), GuestTicks::new(50)),
        Some(vec![0xA5; 4]),
    );
    let refused = InvalidMfcCommand {
        word: MFC_PUT,
        params: MfcParameters {
            lsa: 0,
            eah: 0,
            eal: 0,
            size: 3,
            tag: 2,
        },
        error: MfcCommandError::SizeUnaligned(3),
    };
    rt.dma_queue
        .enqueue_invalid(GuestTicks::new(60), id, refused);
    assert_eq!(rt.land_issuer_dma(id).len(), 1, "the put lands");
    assert!(rt.dma_queue.suspended(id));
    assert_eq!(rt.dma_queue.len(), 1, "only the refused command is queued");
    assert_eq!(held_bytes(&rt), [0; 4]);
}

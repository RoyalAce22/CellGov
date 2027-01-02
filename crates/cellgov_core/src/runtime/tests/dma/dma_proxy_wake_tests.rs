//! Which channel stalls of a unit the completion of a proxy command ends,
//! and which the completion of a transfer that holds no slot ends.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    ChannelStall, ExecutionContext, ExecutionStepResult, ExecutionUnit, StallWake, UnitStatus,
    YieldReason,
};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_time::{Budget, GuestTicks, InstructionCost};

use crate::runtime::state::Runtime;

/// A unit that waits for `wake`.
#[derive(Clone)]
struct Stalled {
    id: UnitId,
    wake: StallWake,
}

impl ExecutionUnit for Stalled {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Blocked
    }

    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        ExecutionStepResult::yielded(YieldReason::ChannelStall, InstructionCost::new(1))
    }

    fn channel_stall(&self) -> Option<ChannelStall> {
        Some(ChannelStall {
            channel: 0,
            wake: self.wake,
        })
    }

    fn snapshot(&self) {}
}

#[test]
fn a_proxy_command_or_a_list_element_ends_no_stall_for_what_it_does_not_free() {
    // Each wait, and whether an own command, a proxy command and an own
    // transfer that holds no slot end it. A list element ahead of the last
    // one is such a transfer.
    let rows = [
        (StallWake::DmaCompletion, true, false, true),
        (StallWake::CommandQueueSlot, true, false, false),
        // [CBEA p:104 s:8.8] the facility covers all transfers to or from the MFC.
        (StallWake::MultisourceSync, true, true, true),
        (StallWake::Event, true, true, true),
        (StallWake::MailboxDelivery, false, false, false),
    ];
    let nothing = ByteRange::new(GuestAddr::new(0), 0).unwrap();
    for (wake, own, proxy, element) in rows {
        let kinds = [
            (false, true, own),
            (true, true, proxy),
            (false, false, element),
        ];
        for (from_proxy, slot, woken) in kinds {
            let mut rt = Runtime::new(GuestMemory::new(16), Budget::new(1), 10);
            let id = rt.registry_mut().register_with(|id| Stalled { id, wake });
            let mut request = DmaRequest::new(DmaDirection::Put, nothing, nothing, id).unwrap();
            if from_proxy {
                request = request.with_proxy_queue();
            }
            if !slot {
                request = request.without_slot();
            }
            let completion = DmaCompletion::new(request, GuestTicks::new(1));
            rt.dma_queue.enqueue(completion, None);
            rt.time = GuestTicks::new(1);
            assert_eq!(rt.fire_dma_completions().len(), 1);
            let status = rt.registry().effective_status(id);
            assert_eq!(
                status == Some(UnitStatus::Runnable),
                woken,
                "{wake:?}, proxy {from_proxy}, slot {slot}"
            );
        }
    }
}

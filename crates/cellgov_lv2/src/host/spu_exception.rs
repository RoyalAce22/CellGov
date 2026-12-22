//! Delivers MFC exception events to the queue connected to an SPU thread's group.
//! The runtime stops the SPUs and leaves the group eligible for termination.
//!
//! Facts: `lv2.spu.exception.event_layout`, `lv2.spu.exception.terminate`, `lv2.spu.exception.data_segment`.

use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::spu::event;

use crate::dispatch::PendingResponse;
use crate::host::Lv2Host;
use crate::sync_primitives::{EventPayload, EventQueueSend};

/// The exception event a group's thread raised, as the queue took it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpuGroupException {
    /// The PPU unit the event woke, with the response it returns.
    pub wake: Option<(UnitId, PendingResponse)>,
}

impl Lv2Host {
    /// The group of SPU thread `unit` and the queue its exception event
    /// goes to, when the thread's group has one connected.
    pub fn spu_exception_queue(&self, unit: UnitId) -> Option<(u32, u32)> {
        let group = self.state.groups.live_group_of(unit)?;
        let queue = self
            .state
            .groups
            .group_event_queue(group, event::GROUP_EXCEPTION)?;
        Some((group, queue))
    }

    /// Sends an MFC exception event to the SPU thread's group queue.
    ///
    /// `npc` is the stopped thread's `SPU_NPC`. `dar` is the faulting effective address.
    /// For an alignment fault, pass zero for `dar`.
    /// If the thread lacks a live group or that group has no connected queue, returns `None`.
    /// If the queue is full or absent, the host drops the event and records an invariant break.
    /// No capture shows what the kernel does in that case.
    pub fn raise_spu_group_exception(
        &mut self,
        unit: UnitId,
        npc: u32,
        cause: u32,
        dar: u64,
    ) -> Option<SpuGroupException> {
        let (group, queue) = self.spu_exception_queue(unit)?;
        let thread = self.state.groups.live_thread_of(unit).unwrap_or_else(|| {
            self.log_invariant_break(
                "host.spu_exception_thread_unknown",
                format_args!("SPU unit {unit:?} of group 0x{group:08x} has no thread id"),
            );
            0
        });
        let payload = EventPayload {
            source: event::GROUP_EXCEPTION_KEY,
            data1: u64::from(group) << 32 | u64::from(thread),
            data2: u64::from(npc) << 32 | u64::from(cause),
            data3: dar,
        };
        let wake = match self
            .state
            .event_queues
            .send_and_wake_or_enqueue(queue, payload)
        {
            EventQueueSend::Enqueued => None,
            EventQueueSend::Woke {
                new_owner,
                out_ptr,
                payload,
            } => self
                .resolve_wake_thread(new_owner, "spu_group_exception.Woke")
                .map(|woken| {
                    (
                        woken,
                        PendingResponse::EventQueueReceive {
                            out_ptr,
                            payload: Some(payload),
                        },
                    )
                }),
            EventQueueSend::Unknown | EventQueueSend::Full => {
                self.log_invariant_break(
                    "host.spu_exception_event_dropped",
                    format_args!(
                        "group 0x{group:08x}: exception queue 0x{queue:08x} took no event"
                    ),
                );
                None
            }
        };
        Some(SpuGroupException { wake })
    }
}

#[cfg(test)]
#[path = "tests/spu_exception_tests.rs"]
mod tests;

//! Timed-wait expiry for LV2 synchronization objects. The runtime calls [`Lv2Host::expire_wait`] at the guest-tick deadline.
//! A wake or response update cancels the unit's deadline first, so expiry requires a waiter record.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;
use cellgov_time::GuestTicks;

use crate::dispatch::{CondMutexKind, ExpiredWait, Lv2BlockReason, PendingResponse};
use crate::host::Lv2Host;
use crate::ppu_thread::PpuThreadId;

impl Lv2Host {
    /// Expires a timed wait and stages `CELL_ETIMEDOUT` for the requester.
    ///
    /// - A mutex timeout leaves ownership unchanged.
    /// - An event queue timeout writes no event.
    /// - An event flag timeout writes its current pattern through a non-null result pointer.
    /// - A condition variable timeout returns after the waiter reacquires the mutex.
    pub fn expire_wait(
        &mut self,
        reason: Lv2BlockReason,
        requester: UnitId,
        tick: GuestTicks,
    ) -> ExpiredWait {
        let Some(thread) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            self.record_invariant_break(
                "expire_wait.unknown_unit",
                format_args!("timed wait expired for {requester:?} with no PPU thread record"),
            );
            return ExpiredWait::default();
        };
        match reason {
            Lv2BlockReason::Mutex { id } => {
                let removed = self.state.mutexes.remove_waiter(id, thread);
                self.expire_unqueued(removed, "mutex", id, requester)
            }
            // The `liblv2.prx` lock wrapper undoes the user-space waiter count when the syscall returns a timeout.
            Lv2BlockReason::LwMutex { id } => {
                let removed = self.state.lwmutexes.remove_waiter(id, thread);
                self.expire_unqueued(removed, "lwmutex", id, requester)
            }
            // A parked waiter holds no semaphore count to restore.
            Lv2BlockReason::Semaphore { id } => {
                let removed = self.state.semaphores.remove_waiter(id, thread);
                self.expire_unqueued(removed, "semaphore", id, requester)
            }
            Lv2BlockReason::EventQueue { id } => {
                let removed = self.state.event_queues.remove_waiter(id, thread).is_some();
                self.expire_unqueued(removed, "equeue", id, requester)
            }
            Lv2BlockReason::EventFlag { id } => {
                // A missing flag also means the waiter record is missing.
                let Some(bits) = self.state.event_flags.lookup(id).map(|e| e.bits()) else {
                    return self.expire_missing_waiter("eflag", id, requester);
                };
                let Some(waiter) = self.state.event_flags.remove_waiter(id, thread) else {
                    return self.expire_missing_waiter("eflag", id, requester);
                };
                self.note_expiry("eflag");
                let mut out = timed_out_wake(requester);
                if waiter.result_ptr != 0 {
                    out.effects.push(Effect::shared_write(
                        ByteRange::contiguous_u32(waiter.result_ptr, 8),
                        WritePayload::from_slice(&bits.to_be_bytes()),
                        requester,
                        tick,
                    ));
                }
                out
            }
            Lv2BlockReason::Cond {
                id,
                mutex_id,
                mutex_kind,
            } => self.expire_cond_wait(id, mutex_id, mutex_kind, requester, thread),
            // An owner's signal can move the waiter from the lightweight condition variable to the lightweight mutex queue.
            // After a timeout, the `liblv2.prx` wait wrapper reacquires the lightweight mutex.
            Lv2BlockReason::LwCond { id, lwmutex_id } => {
                let removed = self.state.lwconds.remove_waiter(id, thread)
                    || self.state.lwmutexes.remove_waiter(lwmutex_id, thread);
                self.expire_unqueued(removed, "lwcond", id, requester)
            }
            Lv2BlockReason::ThreadGroupJoin { .. }
            | Lv2BlockReason::PpuThreadJoin { .. }
            | Lv2BlockReason::Uart
            | Lv2BlockReason::UsbdEvent { .. } => {
                self.record_invariant_break(
                    "expire_wait.untimed_reason",
                    format_args!(
                        "timer entry fired for untimed reason {reason:?} on {requester:?}; \
                         join, uart-receive and usbd-event requests carry no timeout and \
                         must never register a deadline"
                    ),
                );
                ExpiredWait::default()
            }
        }
    }

    /// Stages the timeout result before the waiter reacquires the companion mutex.
    ///
    /// A contended mutex parks the waiter without another deadline. Its next acquisition lets the waiter return `CELL_ETIMEDOUT`.
    fn expire_cond_wait(
        &mut self,
        id: u32,
        mutex_id: u32,
        mutex_kind: CondMutexKind,
        requester: UnitId,
        thread: PpuThreadId,
    ) -> ExpiredWait {
        if mutex_kind == CondMutexKind::LwMutex {
            // The condition variable dispatch refuses a wait on a lightweight mutex.
            self.record_invariant_break(
                "expire_wait.cond_lwmutex",
                format_args!("cond {id} timed out with lwmutex companion (unreachable kind)"),
            );
            return ExpiredWait::default();
        }
        if self.state.conds.signal_to(id, thread).is_err() {
            return self.expire_missing_waiter("cond", id, requester);
        }
        self.note_expiry("cond");
        match self.state.mutexes.try_acquire(mutex_id, thread) {
            Some(crate::sync_primitives::MutexAcquire::Acquired) => timed_out_wake(requester),
            Some(crate::sync_primitives::MutexAcquire::Contended) => {
                if let Err(err) = self.state.mutexes.enqueue_waiter(mutex_id, thread) {
                    self.record_invariant_break(
                        "expire_wait.cond_reenqueue",
                        format_args!(
                            "enqueue_waiter failed for mutex {mutex_id} thread {thread:?}: \
                             {err:?}; waking with ESRCH to avoid stranding"
                        ),
                    );
                    return coded_wake(requester, errno::CELL_ESRCH.into());
                }
                ExpiredWait {
                    woken_unit_ids: vec![],
                    response_updates: vec![(
                        requester,
                        PendingResponse::ReturnCode {
                            code: errno::CELL_ETIMEDOUT.into(),
                        },
                    )],
                    effects: vec![],
                }
            }
            None => {
                self.record_invariant_break(
                    "expire_wait.cond_destroyed_mutex",
                    format_args!("cond {id} timeout references destroyed mutex {mutex_id}"),
                );
                coded_wake(requester, errno::CELL_ESRCH.into())
            }
        }
    }

    /// Reports an expiry after the unit's waiter record disappears.
    ///
    /// The real wake owns the response, so expiry leaves it intact.
    fn expire_missing_waiter(
        &mut self,
        primitive: &'static str,
        id: u32,
        requester: UnitId,
    ) -> ExpiredWait {
        self.record_invariant_break(
            "expire_wait.missing_waiter",
            format_args!(
                "timed {primitive} wait expired for {requester:?} but no waiter record \
                 exists on id {id}; a wake path resolved this wait without cancelling \
                 its timer entry"
            ),
        );
        ExpiredWait::default()
    }

    fn note_expiry(&mut self, primitive: &'static str) {
        *self.obs.wait_timeout_expiries.entry(primitive).or_insert(0) += 1;
    }

    fn expire_unqueued(
        &mut self,
        removed: bool,
        primitive: &'static str,
        id: u32,
        requester: UnitId,
    ) -> ExpiredWait {
        if !removed {
            return self.expire_missing_waiter(primitive, id, requester);
        }
        self.note_expiry(primitive);
        timed_out_wake(requester)
    }
}

fn timed_out_wake(unit: UnitId) -> ExpiredWait {
    coded_wake(unit, errno::CELL_ETIMEDOUT.into())
}

fn coded_wake(unit: UnitId, code: u64) -> ExpiredWait {
    ExpiredWait {
        woken_unit_ids: vec![unit],
        response_updates: vec![(unit, PendingResponse::ReturnCode { code })],
        effects: vec![],
    }
}

#[cfg(test)]
#[path = "tests/expire_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/uart_expiry_tests.rs"]
mod uart_expiry_tests;

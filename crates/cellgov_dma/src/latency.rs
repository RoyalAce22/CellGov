//! Timing models for DMA completion and invalid commands.

use crate::queue::DmaQueue;
use crate::request::DmaRequest;
use cellgov_time::GuestTicks;

/// Fixed-delay latency model: every DMA completes `ticks` after issue.
pub struct FixedLatency {
    ticks: u64,
}

impl FixedLatency {
    /// `ticks == 0` means immediate completion at `now`.
    #[inline]
    pub const fn new(ticks: u64) -> Self {
        Self { ticks }
    }
}

impl DmaLatencyModel for FixedLatency {
    /// # Panics
    ///
    /// Panics if `now + ticks` overflows `u64`.
    fn completion_time(
        &self,
        _req: &DmaRequest,
        now: GuestTicks,
        _queued: &DmaQueue,
    ) -> GuestTicks {
        now.checked_add(GuestTicks::new(self.ticks))
            .expect("completion time within u64 range")
    }

    /// Saturates at the end of guest time.
    fn invalid_command_time(&self, now: GuestTicks, _queued: &DmaQueue) -> GuestTicks {
        now.saturating_add(GuestTicks::new(self.ticks))
    }
}

/// Computes when the queue completes a DMA request or reaches a command
/// the MFC refuses.
///
/// Each method must be a pure function of its arguments and
/// implementation-owned state, deterministic across runs and hosts,
/// and monotone in `now`. The event queue relies on monotonicity to stay
/// sorted without re-validation.
///
/// `queued` holds every command already enqueued and not yet complete,
/// so a model can charge a request for the transfers ahead of it.
pub trait DmaLatencyModel {
    /// Completion tick of `req` if it issues at `now` behind the commands in `queued`.
    ///
    /// Return a tick at or after `now`.
    fn completion_time(&self, req: &DmaRequest, now: GuestTicks, queued: &DmaQueue) -> GuestTicks;

    /// Guest tick at which the queue reaches a refused command issued at `now`.
    ///
    /// Return a tick at or after `now`. The default is `now`.
    fn invalid_command_time(&self, now: GuestTicks, _queued: &DmaQueue) -> GuestTicks {
        now
    }
}

#[cfg(test)]
#[path = "tests/latency_tests.rs"]
mod tests;

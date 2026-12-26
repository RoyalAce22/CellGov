//! The SPU decrementer: a 32-bit count that runs down at the time-base
//! frequency, read through `SPU_RdDec` and loaded through `SPU_WrDec`.
//!
//! [CBEA p:139 s:9.7] each SPU has a 32-bit decrementer; a write to SPU_WrDec loads it and starts it.
//! [CBEA p:139 s:9.7] the SPU decrementers run at the rate of the PPE decrementer, the time base.
//!
//! The model derives the count from guest time through [`cellgov_time::ticks_to_tb`].
//!
//! Facts: `hw.spu.decrementer.measured_rate`.

use cellgov_time::{tb_to_ticks, ticks_to_tb, GuestTicks};

/// One SPU's decrementer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decrementer {
    /// The count at time base `since`.
    value: u32,
    /// The time base at which `value` held. It has no meaning until the first [`Self::advance`].
    since: u64,
    /// The latest time base up to which a look searched for the crossing.
    seen: u64,
    /// Whether the count runs.
    running: bool,
}

impl Decrementer {
    /// The decrementer of a new SPU thread or Raw SPU. It is stopped until the SPU writes a count.
    ///
    /// The console keeps the count that the last program on the same SPE left. CellGov does not
    /// model which SPE a program runs on, so each new count starts at `u32::MAX`.
    ///
    /// [CBEA p:139 s:9.7] a write to SPU_WrDec starts the decrementer.
    ///
    /// Facts: `topic:hw.spu.decrementer.thread_start`.
    pub const fn new() -> Self {
        Self {
            value: u32::MAX,
            since: 0,
            seen: 0,
            running: false,
        }
    }

    /// Whether the count runs.
    pub const fn running(&self) -> bool {
        self.running
    }

    /// Move the count to time base `now`. Returns whether the most
    /// significant bit changed from 0 to 1 on the way: the count passed
    /// zero.
    ///
    /// `now` can be below the time base of an earlier look: another unit's
    /// store looks at the count ahead of the SPU's next step. The count then
    /// goes back up to its value at `now`, and a crossing that the earlier
    /// look returned does not count again.
    ///
    /// [CBEA p:139 s:9.7] a decrementer event occurs when the most significant bit changes from 0 to 1.
    pub fn advance(&mut self, now: u64) -> bool {
        let since = std::mem::replace(&mut self.since, now);
        let seen = self.seen;
        self.seen = seen.max(now);
        if !self.running {
            return false;
        }
        let count_at = |tb: u64| self.value.wrapping_sub(tb.wrapping_sub(since) as u32);
        let crossed = now > seen && now - seen > u64::from(count_at(seen));
        self.value = count_at(now);
        crossed
    }

    /// The count at time base `now`, and whether it crossed zero since
    /// the last look.
    ///
    /// [CBEA p:140 s:9.7.2] reading the decrementer does not change it.
    pub fn read(&mut self, now: u64) -> (u32, bool) {
        let crossed = self.advance(now);
        (self.value, crossed)
    }

    /// Load `value` at time base `now` and start the count. Returns
    /// whether a decrementer event occurs: the old count crossed zero
    /// before the write, or the write itself turns the most significant
    /// bit from 0 to 1.
    ///
    /// [CBEA p:139 s:9.7.1] a loaded value that changes the most significant bit from 0 to 1 signals the event at once; a load of 0 signals it after one decrementer interval.
    pub fn write(&mut self, now: u64, value: u32) -> bool {
        let crossed = self.advance(now);
        let msb = |v: u32| v & 0x8000_0000 != 0;
        let loaded = !msb(self.value) && msb(value);
        self.value = value;
        self.seen = now;
        self.running = true;
        crossed || loaded
    }

    /// Stop the count at time base `now`. Returns whether it crossed zero
    /// before it stopped.
    ///
    /// [CBEA p:152 s:9.11.2] acknowledging the decrementer event while it is disabled stops the decrementer, and no further decrementer events occur.
    pub fn stop(&mut self, now: u64) -> bool {
        let crossed = self.advance(now);
        self.running = false;
        crossed
    }

    /// [`Self::stop`] for a store of another unit at time base `now`. A count
    /// that an earlier look already read at a later time base stops there, so
    /// it does not go back up. Returns whether the count crossed zero before
    /// it stopped.
    ///
    /// [CBEA p:227 s:15.10] MFC_CNTL\[Dh\] halts the decrementer.
    pub fn halt(&mut self, now: u64) -> bool {
        self.stop(now.max(self.seen))
    }

    /// The first guest tick at which the running count passes zero, or
    /// `None` when the count does not run.
    pub fn crossing_tick(&self) -> Option<GuestTicks> {
        if !self.running {
            return None;
        }
        let tb = self
            .since
            .saturating_add(u64::from(self.value))
            .saturating_add(1);
        let tick = tb_to_ticks(tb, 1);
        debug_assert!(tick == u64::MAX || ticks_to_tb(tick) >= tb);
        Some(GuestTicks::new(tick))
    }
}

impl Default for Decrementer {
    fn default() -> Self {
        Self::new()
    }
}

/// The time base at guest tick `now`.
pub fn time_base_at(now: GuestTicks) -> u64 {
    ticks_to_tb(now.raw())
}

#[cfg(test)]
#[path = "tests/decrementer_tests.rs"]
mod tests;

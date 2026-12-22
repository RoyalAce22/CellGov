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
    /// The time base at which `value` held, or `None` before the unit
    /// first looks: the count starts at the unit's first instruction.
    since: Option<u64>,
    /// Whether the count runs.
    running: bool,
}

impl Decrementer {
    /// CellGov starts a new SPU thread's decrementer at `u32::MAX`, running. The captures cannot
    /// tell this start from a start at 0 by the count. A start at 0 would cross zero at once and
    /// leave Tm pending. The `spu_event_edges` capture reads the events pending at thread start
    /// with Tm masked, so it does not settle the start value.
    ///
    /// Facts: `hw.spu.decrementer.thread_entry_count`.
    pub const fn new() -> Self {
        Self {
            value: u32::MAX,
            since: None,
            running: true,
        }
    }

    /// Whether the count runs.
    pub const fn running(&self) -> bool {
        self.running
    }

    /// Whether the unit looked at the count: the first look sets the time
    /// base that every later value runs down from.
    pub const fn started(&self) -> bool {
        self.since.is_some()
    }

    /// Move the count to time base `now`. Returns whether the most
    /// significant bit changed from 0 to 1 on the way: the count passed
    /// zero.
    ///
    /// [CBEA p:139 s:9.7] a decrementer event occurs when the most significant bit changes from 0 to 1.
    pub fn advance(&mut self, now: u64) -> bool {
        let since = *self.since.get_or_insert(now);
        self.since = Some(now);
        if !self.running {
            return false;
        }
        let elapsed = now.saturating_sub(since);
        let crossed = elapsed > u64::from(self.value);
        self.value = self.value.wrapping_sub(elapsed as u32);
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

    /// The first guest tick at which the running count passes zero, or
    /// `None` when the count does not run or has not started.
    pub fn crossing_tick(&self) -> Option<GuestTicks> {
        if !self.running {
            return None;
        }
        let tb = self
            .since?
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

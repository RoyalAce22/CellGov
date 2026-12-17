//! The text runs a block fetches, and their publication at the block
//! boundary.

use super::ppu_unit::PpuExecutionUnit;
use crate::mmu::Access;
use cellgov_effects::Effect;

/// Runs one block reports apart before it collapses them into one
/// span.
pub(super) const FETCH_RUNS_MAX: usize = 8;

/// [`PpuExecutionUnit::fetch_last`] when no run is open.
///
/// The value is odd and every branch form writes a word-aligned
/// target, so no pc reaches it from an aligned entry.
pub(super) const NO_FETCH_RUN: u64 = u64::MAX;

impl PpuExecutionUnit {
    /// Publish what the block did to committed memory.
    ///
    /// The block publishes:
    /// - the stores it buffered;
    /// - the text it fetched;
    /// - the R and C writes of its table searches.
    ///
    /// The stores and the text reach the effect list once, at the block
    /// boundary. That keeps apart the two orders a write to the text
    /// region and a fetch of it can take, with no packet per fetch. A
    /// thread that translates publishes the stores and the text at real
    /// addresses.
    pub(super) fn close_block(&mut self, effects: &mut Vec<Effect>) {
        let translates = self.translates();
        if translates {
            self.flush_real_stores(effects);
            self.publish_table_writes(effects);
        } else {
            self.store_buf.flush(effects, self.id);
        }
        if self.fetch_last != NO_FETCH_RUN {
            self.fetch_runs.push((self.fetch_start, self.fetch_last));
            self.fetch_last = NO_FETCH_RUN;
        }
        if translates {
            self.publish_real_fetches(effects);
            self.publish_table_reads(effects);
        } else {
            for (start, last) in self.fetch_runs.drain(..) {
                let range = cellgov_mem::ByteRange::new(
                    cellgov_mem::GuestAddr::new(start),
                    last - start + 4,
                )
                .expect("the memory holds the run's last word, so its end is a u64");
                effects.push(Effect::SharedReadIntent {
                    range,
                    source: self.id,
                });
            }
        }
        if self.state.clock_read {
            effects.push(Effect::ClockRead { source: self.id });
        }
    }

    /// Extend the run in flight, or start another.
    ///
    /// A run continues only at the word after its last word. The word
    /// after the last word of the effective space is at 0, and a fetch
    /// there starts another run.
    #[inline(always)]
    pub(super) fn note_fetch(&mut self, pc: u64) {
        // Every branch form writes a target with the low two bits
        // clear, so the sentinel's odd address names no fetch. The
        // assertion pins that rather than trusting it.
        debug_assert_ne!(pc, NO_FETCH_RUN, "a fetch at the no-run sentinel address");
        if self.fetch_last.checked_add(4) == Some(pc) {
            self.fetch_last = pc;
        } else {
            self.start_fetch_run(pc);
        }
    }

    /// Drop the runs the block recorded without publishing them.
    ///
    /// A discarded batch retired nothing, so the text it fetched
    /// reaches no effect list. An open run left behind would instead
    /// publish at the next block's boundary, naming addresses that
    /// block never fetched.
    pub(super) fn drop_fetch_runs(&mut self) {
        self.fetch_last = NO_FETCH_RUN;
        self.fetch_runs.clear();
    }

    /// Close the run in flight and open one at `pc`.
    ///
    /// Cold: a block reaches it once, plus once per branch it takes.
    /// Past [`FETCH_RUNS_MAX`] runs it stops tracking them apart and
    /// keeps one span, which is what a loop body would otherwise cost
    /// a run per iteration.
    ///
    /// A translating thread keeps one span only when one fetch
    /// translation holds all of it. A wider span names effective
    /// addresses the block did not fetch, which have no real address,
    /// and every address an effect carries is real. Otherwise its runs
    /// stay apart and the block keeps each run once, so a loop body
    /// costs no run per iteration.
    #[cold]
    fn start_fetch_run(&mut self, pc: u64) {
        if self.fetch_last == NO_FETCH_RUN {
            self.fetch_start = pc;
            self.fetch_last = pc;
            return;
        }
        let run = (self.fetch_start, self.fetch_last);
        if self.fetch_runs.len() >= FETCH_RUNS_MAX {
            let (start, last) = self
                .fetch_runs
                .iter()
                .fold((run.0.min(pc), run.1.max(pc)), |(s, l), &(rs, rl)| {
                    (s.min(rs), l.max(rl))
                });
            if self.one_fetch_span(start, last) {
                self.fetch_runs.clear();
                self.fetch_start = start;
                self.fetch_last = last;
                return;
            }
            if self.fetch_runs.contains(&run) {
                self.fetch_start = pc;
                self.fetch_last = pc;
                return;
            }
        }
        self.fetch_runs.push(run);
        self.fetch_start = pc;
        self.fetch_last = pc;
    }

    /// Whether the block can report the span from `start` through the
    /// word at `last` as one span: the thread does not translate, or
    /// one fetch translation holds the whole span.
    fn one_fetch_span(&self, start: u64, last: u64) -> bool {
        !self.translates()
            || self
                .translations
                .lookup(Access::Fetch, start)
                .is_some_and(|t| t.real(last + 3).is_some())
    }
}

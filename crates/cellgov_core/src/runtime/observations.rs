//! What host-side code did during one step, outside every unit's batch.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;

use super::spaces::AddressSpaceId;
use super::{CallEvent, HostWrite};

/// A step's position in a run: the count of steps taken before it.
///
/// A refused step takes no position, so the step after it carries the
/// same index, and that step empties what the refused one recorded. A
/// restore rewinds the count with the rest of the state. The index is
/// one less than the step number a [`crate::RuntimeTap`] receives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StepIndex(u64);

impl StepIndex {
    /// The index of the step taken after `raw` others.
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// The count of steps taken before this one.
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// What [`crate::Runtime::commit_step`] needs to know about the step it
/// closes: its index, the unit that ran it and that unit's space.
///
/// Only [`crate::Runtime::step`] makes one, so the commit takes the unit
/// and space from the step itself. Each token also carries a serial
/// that a restore does not rewind, so a step taken before a restore
/// never matches one taken after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepToken {
    index: StepIndex,
    unit: UnitId,
    space: AddressSpaceId,
    serial: u64,
}

impl StepToken {
    pub(super) const fn new(
        index: StepIndex,
        unit: UnitId,
        space: AddressSpaceId,
        serial: u64,
    ) -> Self {
        Self {
            index,
            unit,
            space,
            serial,
        }
    }

    /// The step's position in the run.
    pub const fn index(self) -> StepIndex {
        self.index
    }

    /// The unit the step ran.
    pub const fn unit(self) -> UnitId {
        self.unit
    }

    /// The space the step's batch commits into.
    pub const fn space(self) -> AddressSpaceId {
        self.space
    }
}

impl std::fmt::Display for StepIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// What host-side code did during the step [`Self::step`] names.
///
/// None of it is in the step's own effect list. Read it through
/// [`crate::Runtime::observations`], which states the phases it covers.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct StepObservations {
    /// The step these records belong to; [`StepToken::index`] carries
    /// the same value.
    pub step: StepIndex,
    /// Guest ranges host-side code wrote, in the order they landed.
    ///
    /// An LV2 handler's out parameter, a wake continuation, a DMA
    /// payload, the RSX mirrors and the shared-view replications are all
    /// here. A [`crate::Runtime::place_bytes`] placement is not.
    pub host_writes: Vec<HostWrite>,
    /// Effects an LV2 handler applied, in the order they landed.
    ///
    /// A dropped effect is absent. The guest writes among them are also
    /// in [`Self::host_writes`].
    pub lv2_effects: Vec<Effect>,
    /// The Raw SPUs whose state another processor reached, each with the
    /// offsets of its window the access named.
    ///
    /// - A local-store access names its bytes.
    /// - A register access names the whole problem-state area.
    /// - A `sys_raw_spu_read_puint_mb` that takes the interrupt
    ///   mailbox's message names the whole problem-state area.
    ///
    /// The Raw SPU's own steps read that state, and this list records
    /// none of them.
    pub problem_state_accesses: Vec<(UnitId, ByteRange)>,
    /// DMA completions the step's commit fired, each with whether an
    /// inline payload carried its bytes.
    ///
    /// A completion the step fired itself, at entry or in the time warp,
    /// is not here. The flag is what [`cellgov_dma::DmaQueue::pending`]
    /// carries, and for the same reason: a payloaded transfer reads no
    /// source at completion.
    pub dma_completions: Vec<(cellgov_dma::DmaCompletion, bool)>,
    /// The calls of the guest, the returns of blocked system calls and the
    /// reads of reserved regions, in order.
    ///
    /// A call that waited for a runnable clock is here in the step that
    /// answered it.
    pub calls: Vec<CallEvent>,
    /// The invariant breaks of the LV2 host that the runtime took, in order.
    pub invariant_breaks: Vec<HostInvariantBreak>,
}

/// One invariant break of the LV2 host, as the runtime took it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostInvariantBreak {
    /// The unit whose call or step the runtime handled when it took the break.
    /// It is `None` if the runtime took the break in the pass of a timer or a
    /// device, or between two steps.
    pub unit: Option<UnitId>,
    /// Whether the host logged the break while it answered a system call of
    /// `unit`. The outcome of that call can then state the same missing part.
    pub in_answer: bool,
    /// The break.
    pub broken: cellgov_lv2::InvariantBreak,
}

impl StepObservations {
    /// Empty every record and stamp them with `step`.
    pub(super) fn reset(&mut self, step: StepIndex) {
        let Self {
            step: stamp,
            host_writes,
            lv2_effects,
            problem_state_accesses,
            dma_completions,
            calls,
            invariant_breaks,
        } = self;
        *stamp = step;
        host_writes.clear();
        lv2_effects.clear();
        problem_state_accesses.clear();
        dma_completions.clear();
        calls.clear();
        invariant_breaks.clear();
    }
}

#[cfg(test)]
#[path = "tests/break_in_answer_tests.rs"]
mod break_in_answer_tests;

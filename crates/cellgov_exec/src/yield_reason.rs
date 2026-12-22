//! The closed set of reasons a unit's `run_until_yield` can return.
//!
//! Architecture-specific yield vocabularies (PPU-specific,
//! SPU-specific, RSX-specific) belong in arch crates as wrapper
//! enums on top of this set, not as additional variants here.

/// Why an execution unit yielded to the runtime.
///
/// Discriminants are part of the binary trace format. Append new variants without renumbering existing ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::VariantArray)]
#[repr(u8)]
pub enum YieldReason {
    /// Scheduler-granted budget exhausted before a more meaningful
    /// yield point. The unit stays runnable.
    BudgetExhausted = 0,
    /// Mailbox operation that needs runtime arbitration: send into
    /// a full mailbox, receive from an empty one, or any access
    /// whose visibility depends on the commit pipeline.
    MailboxAccess = 1,
    /// DMA request submitted; yielding so the runtime can stage it
    /// and decide its modeled completion time. The unit may continue
    /// after acknowledgement -- this does not imply blocking.
    DmaSubmitted = 2,
    /// Blocked on a previously-submitted DMA transfer reaching its
    /// modeled completion time.
    DmaWait = 3,
    /// Blocked on a `cellgov_sync` primitive: signal, barrier, mutex,
    /// or any state machine there that produced a block condition.
    WaitingSync = 4,
    /// Abstract guest syscall invoked; yielding so the runtime can
    /// route through LV2 dispatch. `syscall_args` on the step
    /// result carries the syscall number and argument registers.
    Syscall = 5,
    /// The unit took an interrupt at its vector and stays runnable.
    ///
    /// `LocalDiagnostics::interrupt` names the interrupt.
    InterruptBoundary = 6,
    /// Fault raised. The step's effects are discarded wholesale,
    /// the fault is recorded in the trace, and the unit moves to
    /// its fault-handling state.
    Fault = 7,
    /// Terminal: the runtime should remove the unit from the
    /// runnable set after observing this.
    Finished = 8,
    /// A blocking channel access found its channel count at zero. The
    /// instruction did not retire: the unit parks with its program
    /// counter on it and runs it again when the channel's producer
    /// wakes the unit. The unit names the channel and its waker through
    /// `ExecutionUnit::channel_stall`.
    ///
    /// Discriminant 9 is the trace-only hypercall reason, so raw values
    /// stay equal to the trace's.
    ///
    /// [SPU-ISA p:247 s:11] an access to a channel without capacity stops instruction processing until capacity is available.
    ChannelStall = 10,
}

impl YieldReason {
    /// Whether this yield releases the round-robin preference for a unit holding a critical section.
    pub fn breaks_critical_section(&self) -> bool {
        match self {
            YieldReason::WaitingSync
            | YieldReason::DmaWait
            | YieldReason::ChannelStall
            | YieldReason::Finished
            | YieldReason::Fault => true,
            YieldReason::BudgetExhausted
            | YieldReason::MailboxAccess
            | YieldReason::DmaSubmitted
            | YieldReason::Syscall
            | YieldReason::InterruptBoundary => false,
        }
    }

    /// Whether this yield accounts for a park without a corresponding effect.
    ///
    /// This covers parks that the commit pipeline counts under a `BlockReason`. LV2 syscall parks use status overrides.
    pub fn parks_without_an_effect(&self) -> bool {
        match self {
            YieldReason::DmaWait | YieldReason::ChannelStall => true,
            YieldReason::WaitingSync
            | YieldReason::MailboxAccess
            | YieldReason::BudgetExhausted
            | YieldReason::DmaSubmitted
            | YieldReason::Syscall
            | YieldReason::InterruptBoundary
            | YieldReason::Fault
            | YieldReason::Finished => false,
        }
    }

    /// Whether this yield permits the trivial-commit fast path.
    ///
    /// That path skips LV2 response handling and does not park a stalled channel.
    pub fn allows_trivial_fast_path(&self) -> bool {
        match self {
            YieldReason::Syscall | YieldReason::Finished | YieldReason::ChannelStall => false,
            YieldReason::BudgetExhausted
            | YieldReason::MailboxAccess
            | YieldReason::DmaSubmitted
            | YieldReason::DmaWait
            | YieldReason::WaitingSync
            | YieldReason::InterruptBoundary
            | YieldReason::Fault => true,
        }
    }
}

#[cfg(test)]
#[path = "tests/yield_reason_tests.rs"]
mod tests;

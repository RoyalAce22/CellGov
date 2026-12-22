//! Holds the creation attributes, lifecycle state and join result for each PPU thread.

use super::block_reason::GuestBlockReason;
use super::id::PpuThreadId;
use cellgov_event::UnitId;

/// Lifecycle state of a PPU thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PpuThreadState {
    /// Ready to run.
    Runnable,
    /// Parked on a guest-LV2 condition.
    Blocked(GuestBlockReason),
    /// Called `sys_ppu_thread_exit`; `exit_value` is populated.
    Finished,
}

impl PpuThreadState {
    /// An unstarted or parked thread counts as alive.
    pub fn is_alive(&self) -> bool {
        match self {
            PpuThreadState::Runnable | PpuThreadState::Blocked(_) => true,
            PpuThreadState::Finished => false,
        }
    }

    /// Returns whether a join can read the exit value from [`Self::Finished`].
    pub fn is_finished(&self) -> bool {
        match self {
            PpuThreadState::Finished => true,
            PpuThreadState::Runnable | PpuThreadState::Blocked(_) => false,
        }
    }
}

/// Attributes captured from `sys_ppu_thread_create`.
#[derive(Debug, Clone)]
pub struct PpuThreadAttrs {
    /// Entry-point PC resolved from the OPD's first word.
    pub entry: u64,
    /// Argument loaded into `r3` at entry.
    pub arg: u64,
    /// Lowest address of the child's stack region; stack grows
    /// down from `stack_base + stack_size`.
    pub stack_base: u32,
    /// Size in bytes of the child's stack region.
    pub stack_size: u32,
    /// Scheduling priority, 0 the highest: the runtime gives the PPE's
    /// two hardware threads to the runnable threads it ranks first.
    pub priority: u32,
    /// The thread's TLS base.
    ///
    /// - For a child from `sys_ppu_thread_create`, the guest supplies `r13` in its `tls` word.
    ///   The syscall uses the word without validation.
    /// - The boot primary records the ELF's `PT_TLS` address, or zero if it has no `PT_TLS` segment.
    /// - A spawned process's primary records zero.
    pub tls_base: u32,
}

/// Outcome of [`super::PpuThreadTable::add_join_waiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddJoinWaiter {
    /// Waiter enqueued on the target.
    Parked,
    /// Target is not in the table.
    UnknownTarget,
    /// Caller attempted to park a thread on itself.
    SelfJoin,
    /// Target is already `Finished`.
    TargetAlreadyFinished,
    /// Target is not joinable.
    TargetNotJoinable,
}

/// A single PPU thread tracked by the host.
#[derive(Debug, Clone)]
pub struct PpuThread {
    /// Guest-facing thread id.
    pub id: PpuThreadId,
    /// Runtime execution-unit id.
    pub unit_id: UnitId,
    /// Current lifecycle state.
    pub state: PpuThreadState,
    /// Creation attributes; immutable after create.
    pub attrs: PpuThreadAttrs,
    /// Exit value from `sys_ppu_thread_exit`.
    pub exit_value: Option<u64>,
    /// Waiters that `mark_finished` drains when the target exits.
    pub join_waiters: Vec<PpuThreadId>,
    /// Start gate for the thread's execution unit.
    /// A child waits for `sys_ppu_thread_start`. A primary thread starts with its process.
    pub started: bool,
    /// Whether a join may collect the thread.
    /// Thread exit collects a detached or non-joinable thread.
    pub joinable: bool,
}

/// Outcome of [`super::PpuThreadTable::start`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartThread {
    /// The thread was waiting for its start; its unit may now run.
    Started(UnitId),
    /// No thread has the id.
    UnknownTarget,
    /// The thread was already started.
    AlreadyStarted,
}

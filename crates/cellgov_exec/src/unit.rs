//! The `ExecutionUnit` trait and `UnitStatus` enum.

use crate::context::ExecutionContext;
use crate::interrupt_return::{BoundaryRegisters, SaveRestore};
use crate::step_result::ExecutionStepResult;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::ppu_issue::{PPU_DERAT_CLASSES, PPU_L2_RC_MACHINES};
use cellgov_time::Budget;
use std::cmp::Reverse;

/// Coarse runnability state queried by the scheduler.
///
/// Finer-grained reasons for the most recent yield live in
/// [`crate::YieldReason`]; internal arch state lives on the unit
/// itself.
///
/// Discriminants are part of the binary trace format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::VariantArray)]
#[repr(u8)]
pub enum UnitStatus {
    /// Eligible to be scheduled.
    Runnable = 0,
    /// Parked, waiting on an external event. The scheduler sees only
    /// the opaque state and skips the unit. The subsystem that parks
    /// the unit keeps the reason:
    ///
    /// - the commit pipeline in `cellgov_core`, for mailbox, event and
    ///   DMA waits;
    /// - `cellgov_lv2`, for LV2 waits such as a PPU thread `join`.
    Blocked = 1,
    /// Has raised a fault; kept out of the runnable set. Return to
    /// `Runnable` is architecture-specific.
    Faulted = 2,
    /// Out of the runnable set after the runtime observes this; the
    /// runtime can keep its snapshots for the trace. Terminal
    /// unless the unit reports a stopped state through
    /// [`ExecutionUnit::stop_registers`], which [`ExecutionUnit::restart`]
    /// resumes from.
    Finished = 3,
    /// Held out of the runnable set because its SPU thread group is
    /// suspended. A unit never reports this itself: the runtime reports
    /// it over a Runnable or Blocked status until the group resumes.
    Suspended = 4,
}

/// What a PPE thread's recent work costs another PPE thread.
///
/// The fields hold five kinds of cost:
///
/// - the cycles the thread's stalls at the shared issue point add to each
///   instruction of the other thread, past the cycle it is ready;
/// - the interval the thread's own issues leave a thread it outranks;
/// - the thread's share of recent cycles in LV2 calls, which slows the
///   other thread's LV2 calls;
/// - the tasks the thread's misses keep on the read-and-claim machines of
///   the shared L2, which the other thread's misses wait for;
/// - the thread's entries in the shared data ERAT, which take ways from
///   the other thread's entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PpeIssuePressure {
    /// Added to each instruction other than a multiply or a VSU
    /// instruction.
    pub cycles: u32,
    /// Added to each instruction that issues to the VSU alone.
    pub vsu_cycles: u32,
    /// Added to each multiply.
    pub multiply_cycles: u32,
    /// The whole cycles of the thread's stalls behind its divides.
    ///
    /// They are part of [`Self::cycles`], [`Self::vsu_cycles`] and
    /// [`Self::multiply_cycles`]. Such a stall stops both threads for its
    /// whole length, so the receiving thread waits it on top of its hold
    /// for the sibling's dispatch group.
    pub divide_cycles: u32,
    /// The fraction of a cycle, out of 256, the divide stalls add past
    /// [`Self::divide_cycles`].
    ///
    /// The receiving thread carries it from one instruction to the next,
    /// and waits one cycle more each time the carry reaches a whole cycle.
    pub divide_fraction: u32,
    /// The share, out of 256, of a multiply's own unit hold that the
    /// multiply waits again on top of [`Self::multiply_cycles`].
    pub multiply_hold_share: u32,
    /// The cycles the thread's recent `mtvscr` instructions add to each
    /// instruction, in place of the other fields when larger.
    ///
    /// A store waits a fixed share of it. These instructions of the
    /// receiving thread do not wait it:
    ///
    /// - its own `mtvscr`;
    /// - its VSU work before the fence of its own last `mtvscr` lifts.
    pub vscr_cycles: u32,
    /// The cycles the thread's recent `mtvscr` drains add on top of [`Self::vscr_cycles`].
    ///
    /// A drain is the wait of an `mtvscr` for its own thread's held VSU
    /// work. A store waits all of it. An instruction that issues to the VSU
    /// alone waits only the part past its own wait at issue. An instruction
    /// that does not wait [`Self::vscr_cycles`] does not wait it.
    pub drain_cycles: u32,
    /// The thread's recent mean cycles an instruction that its VSU work
    /// holds the head of the shared VSU issue queue.
    ///
    /// A VSU instruction of the receiving thread that its own `mtvscr`
    /// fence holds waits these cycles when it leaves the queue.
    pub queue_cycles: u32,
    /// The part of [`Self::queue_cycles`] that the thread's VSU work spent
    /// at its own `mtvscr` fence.
    ///
    /// A VSU instruction of the receiving thread that no fence holds,
    /// other than an `mtvscr`, waits these cycles when it leaves the queue.
    pub fence_cycles: u32,
    /// The share, out of 256, of the thread's recent cycles spent in LV2
    /// calls. The larger the share, the longer an LV2 call of the
    /// receiving thread takes.
    pub kernel_share: u32,
    /// The thread's mean own cycles an instruction, past what a sibling
    /// added, in 1/256 cycle: a thread it outranks issues no more often.
    /// The runtime passes zero from a sibling that does not outrank the
    /// receiving thread.
    pub issue_interval: u32,
    /// The fewest cycles between two dispatch groups of the receiving
    /// thread while the thread's divides stall the shared issue point back
    /// to back; zero otherwise.
    ///
    /// While it is nonzero, the receiving thread waits it in place of each
    /// stall at the shared issue point that the other fields add. This
    /// includes [`Self::vscr_cycles`], [`Self::drain_cycles`] and the carry
    /// of [`Self::divide_fraction`].
    pub window_cycles: u32,
    /// The tasks the thread's misses keep on the read-and-claim machines
    /// of the L2 that both PPE threads share, longest first.
    ///
    /// A receiving thread has only the machines these tasks leave free.
    pub l2_tasks: [L2Task; PPU_L2_RC_MACHINES],
    /// The thread's cycle when [`Self::l2_tasks`] cut a task's remaining
    /// cycles to the longest task a machine takes, or zero.
    ///
    /// A thread whose machines stay that far ahead sends the same tasks
    /// after each step. The receiving thread reads a change of this cycle
    /// as a step of the thread, and counts the tasks from its own cycle
    /// again.
    pub l2_epoch: u64,
    /// The thread's entries in each class of the data ERAT that both PPE
    /// threads share, by class.
    ///
    /// A receiving thread cannot hit on these entries, but they take ways
    /// of the class from its own entries.
    pub derat: [DeratClass; PPU_DERAT_CLASSES],
    /// The thread whose entries [`Self::derat`] holds, or `None` when the
    /// runtime names no thread.
    ///
    /// The receiving thread compares use counts only with the counts the
    /// same thread gave it last.
    pub derat_source: Option<UnitId>,
}

/// A PPE thread's entries in one class of the shared data ERAT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct DeratClass {
    /// The ways of the class that hold the thread's entries.
    pub ways: u8,
    /// The thread's lookups in the class, as a count that wraps.
    ///
    /// When the count changes, the thread used the class after the
    /// receiving thread last saw it, so its entries are the more recent.
    /// This holds while one thread's pressure gives the receiving thread
    /// its counts ([`PpeIssuePressure::max`]).
    pub uses: u32,
    /// The thread's invalidations of its own entries in the class, as a
    /// count that wraps.
    ///
    /// When only this count changes, the thread's entries left ways of the
    /// class with no lookup, and the receiving thread can fill them. The
    /// thread's surviving entries do not become the more recent.
    pub drops: u32,
}

impl DeratClass {
    /// A class that holds none of the thread's entries.
    pub const EMPTY: Self = Self {
        ways: 0,
        uses: 0,
        drops: 0,
    };
}

/// One task of a read-and-claim machine of the L2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct L2Task {
    /// The cycles until the machine completes the task, counted from the
    /// thread's next issue. Zero for a free machine.
    pub remaining: u32,
    /// The L2 congruence class of the task's line. Zero for a free
    /// machine.
    pub class: u32,
    /// What the task does. [`L2TaskKind::Flush`] for a free machine.
    pub kind: L2TaskKind,
}

impl L2Task {
    /// A free machine.
    pub const FREE: Self = Self {
        remaining: 0,
        class: 0,
        kind: L2TaskKind::Flush,
    };
}

/// What a task of a read-and-claim machine of the L2 does.
///
/// A receiving thread counts the other thread's touches against the limit
/// that the L2 sets for the machines that touches use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum L2TaskKind {
    /// A `dcbf` of a line the L2 does not hold, or no task.
    #[default]
    Flush,
    /// The fetch of a line from memory for a load.
    Reload,
    /// The fetch of a line from memory for a touch.
    Touch,
    /// The fetch of a line from memory for a store.
    Store,
}

impl PpeIssuePressure {
    /// A thread whose stalls add nothing.
    pub const NONE: Self = Self {
        cycles: 0,
        vsu_cycles: 0,
        multiply_cycles: 0,
        divide_cycles: 0,
        divide_fraction: 0,
        multiply_hold_share: 0,
        vscr_cycles: 0,
        drain_cycles: 0,
        queue_cycles: 0,
        fence_cycles: 0,
        kernel_share: 0,
        issue_interval: 0,
        window_cycles: 0,
        l2_tasks: [L2Task::FREE; PPU_L2_RC_MACHINES],
        l2_epoch: 0,
        derat: [DeratClass::EMPTY; PPU_DERAT_CLASSES],
        derat_source: None,
    };

    /// The larger of each field, with the divide stall taken whole and the
    /// L2 epochs summed.
    ///
    /// [`Self::divide_cycles`] and [`Self::divide_fraction`] are one stall,
    /// so the two come from the pressure whose divide stall is the larger.
    /// [`Self::l2_tasks`] keeps the longest tasks of the two, because
    /// the L2 has no more machines than one list holds.
    ///
    /// [`Self::l2_epoch`] is the wrapping sum of the two. Each thread's
    /// cycle only grows, so the sum changes when either thread steps with a
    /// task cut. The larger of the two would miss a step of the thread with
    /// the smaller cycle. Two changes between two reads can cancel: one
    /// thread's cycle grows by the cycle that another drops to 0.
    ///
    /// [`Self::derat`] and [`Self::derat_source`] come whole from one
    /// pressure, chosen by `larger_erat`. The PPE has one other hardware
    /// thread, so one thread's entries stand for it. A sum of the use
    /// counts of several threads would change whenever a thread blocks or
    /// wakes. The thread that gives [`Self::derat`] changes in these cases:
    ///
    /// - It blocks while another thread is runnable.
    /// - Another thread wakes.
    /// - Another thread's entries come to take more ways.
    ///
    /// With no other thread runnable it does not change
    /// ([`ExecutionUnit::ppe_derat_source`]). The receiving thread takes a
    /// new thread's counts as seen, and reads no class as a lookup
    /// ([`Self::derat_source`]).
    #[must_use]
    pub fn max(self, other: Self) -> Self {
        // The producer splits one divide stall, in 1/256 cycle, into whole
        // cycles and the rest. A whole cycle from one sibling and a fraction
        // from another would make a stall longer than either sibling's.
        let divide = |p: &Self| (u64::from(p.divide_cycles) << 8) + u64::from(p.divide_fraction);
        let divides = if divide(&other) > divide(&self) {
            other
        } else {
            self
        };
        let erat = larger_erat(self, other);
        Self {
            cycles: self.cycles.max(other.cycles),
            vsu_cycles: self.vsu_cycles.max(other.vsu_cycles),
            multiply_cycles: self.multiply_cycles.max(other.multiply_cycles),
            divide_cycles: divides.divide_cycles,
            divide_fraction: divides.divide_fraction,
            multiply_hold_share: self.multiply_hold_share.max(other.multiply_hold_share),
            vscr_cycles: self.vscr_cycles.max(other.vscr_cycles),
            drain_cycles: self.drain_cycles.max(other.drain_cycles),
            queue_cycles: self.queue_cycles.max(other.queue_cycles),
            fence_cycles: self.fence_cycles.max(other.fence_cycles),
            kernel_share: self.kernel_share.max(other.kernel_share),
            issue_interval: self.issue_interval.max(other.issue_interval),
            window_cycles: self.window_cycles.max(other.window_cycles),
            l2_tasks: longest_tasks(&self.l2_tasks, &other.l2_tasks),
            l2_epoch: self.l2_epoch.wrapping_add(other.l2_epoch),
            derat: erat.derat,
            derat_source: erat.derat_source,
        }
    }
}

/// Of `a` and `b`, the pressure whose entries take more ways of the data
/// ERAT. A tie goes to the one with a named thread, then the lower thread
/// id, then the larger array.
fn larger_erat(a: PpeIssuePressure, b: PpeIssuePressure) -> PpeIssuePressure {
    let key = |p: &PpeIssuePressure| {
        let ways: u32 = p.derat.iter().map(|c| u32::from(c.ways)).sum();
        (ways, p.derat_source.map(Reverse), p.derat)
    };
    if key(&b) > key(&a) {
        b
    } else {
        a
    }
}

/// The [`PPU_L2_RC_MACHINES`] longest tasks of `a` and `b`, longest first.
fn longest_tasks(
    a: &[L2Task; PPU_L2_RC_MACHINES],
    b: &[L2Task; PPU_L2_RC_MACHINES],
) -> [L2Task; PPU_L2_RC_MACHINES] {
    let mut all = [L2Task::FREE; 2 * PPU_L2_RC_MACHINES];
    all[..PPU_L2_RC_MACHINES].copy_from_slice(a);
    all[PPU_L2_RC_MACHINES..].copy_from_slice(b);
    all.sort_unstable_by(|x, y| y.cmp(x));
    let mut out = [L2Task::FREE; PPU_L2_RC_MACHINES];
    out.copy_from_slice(&all[..PPU_L2_RC_MACHINES]);
    out
}

/// Canonical PPU fingerprint input set.
///
/// One field list shared by three consumers: `PpuState::state_hash`
/// folds exactly these fields, `TraceRecord::PpuStateFull` carries
/// them, and the zoom diff walker enumerates them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PpuFingerprint {
    /// General-purpose registers r0..r31.
    pub gpr: [u64; 32],
    /// Link register.
    pub lr: u64,
    /// Count register.
    pub ctr: u64,
    /// Fixed-point exception register.
    pub xer: u64,
    /// Condition register.
    pub cr: u32,
    /// Active reservation's 128-byte line address, if held.
    pub reservation_line: Option<u64>,
    /// Floating-point status and control register.
    pub fpscr: u32,
    /// AltiVec VR-usage mask.
    pub vrsave: u32,
    /// Floating-point registers f0..f31 as raw bit patterns.
    pub fpr: [u64; 32],
    /// Vector registers v0..v31, byte 0 of each the most significant.
    pub vr: [u128; 32],
    /// Vector status and control register.
    pub vscr: u32,
    /// The supervisor registers' digest. For a thread with no supervisor
    /// registers, the MSR bits FP and VXU that the thread set by
    /// use.
    pub supervisor: u64,
}

/// Canonical SPU fingerprint input set.
///
/// The SPU counterpart of [`PpuFingerprint`]: `SpuState::state_hash`
/// folds exactly these fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpuFingerprint {
    /// Registers r0..r127, byte 0 of each the most significant.
    pub regs: [u128; 128],
    /// Floating-point status and control register.
    pub fpscr: u128,
    /// Local storage limit register.
    pub lslr: u32,
    /// Interrupt-enable state.
    pub interrupts_enabled: bool,
    /// State save and restore register 0.
    pub srr0: u32,
    /// Line address of the local reservation, if held.
    pub reservation_line: Option<u64>,
}

/// A resumable execution unit: something that can take a budget, run
/// for some guest time, and return a step result.
///
/// Implementations communicate with the runtime through
/// `ExecutionContext` input and `Effect` output only. They do not
/// import scheduler types and do not mutate guest-visible state
/// directly.
///
/// **Snapshot rule (required for replay).** `Self::Snapshot` must be
/// pure deterministic data: no raw pointers, no host handles, no
/// allocator-dependent internals, no mutex guards, no references
/// into runtime-owned memory. A snapshot must be reconstructible
/// into an equivalent unit state on a different host.
pub trait ExecutionUnit {
    /// Pure deterministic state capture used for replay and assertions.
    type Snapshot;

    /// Stable identifier assigned at registration time.
    fn unit_id(&self) -> UnitId;

    /// Coarse runnability state queried by the scheduler.
    fn status(&self) -> UnitStatus;

    /// Run until the unit yields, consuming up to `budget` and
    /// observing only the readonly state in `ctx`.
    ///
    /// Effects are pushed into `effects` in emission order. The
    /// runtime relies on stable intra-step ordering for validation,
    /// conflict diagnostics, fault attribution, and trace
    /// reconstruction.
    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult;

    /// Capture current state as deterministic data per the snapshot
    /// rule on the trait.
    fn snapshot(&self) -> Self::Snapshot;

    /// Drain `(pc, state_hash)` pairs retired during the most recent
    /// `run_until_yield`, in retirement order. The default returns an
    /// empty vec and allocates nothing.
    ///
    /// The caller assigns monotonic step indices; the unit does not
    /// know its own position in the global step sequence.
    fn drain_retired_state_hashes(&mut self) -> Vec<(u64, u64)> {
        Vec::new()
    }

    /// Drain full-register snapshots collected during the most recent
    /// `run_until_yield` inside the unit's configured zoom-in window.
    /// Each entry is `(step, pc, fingerprint)` in retirement order,
    /// where `step` is the unit's retirement counter at capture -- the
    /// same units the window bounds use -- so a window that opens
    /// mid-run still stamps each snapshot with its true step.
    fn drain_retired_state_full(&mut self) -> Vec<(u64, u64, PpuFingerprint)> {
        Vec::new()
    }

    /// Drain `(step, pc, state_hash)` triples for the SPU instructions
    /// retired during the most recent `run_until_yield`, in retirement
    /// order. `step` is the unit's own retirement counter. The default
    /// returns an empty vec and allocates nothing.
    ///
    /// A unit collects them only when
    /// [`ExecutionContext::trace_per_step`] is true.
    fn drain_retired_spu_state_hashes(&mut self) -> Vec<(u64, u64, u64)> {
        Vec::new()
    }

    /// Drain the SPU full-state snapshots collected during the most
    /// recent `run_until_yield` inside the unit's zoom-in window, as
    /// `(step, pc, fingerprint)` in retirement order. `step` matches the
    /// step of the same instruction's hash.
    fn drain_retired_spu_state_full(&mut self) -> Vec<(u64, u64, SpuFingerprint)> {
        Vec::new()
    }

    /// Drain the barrier instructions retired during the most recent
    /// `run_until_yield`, in retirement order. The default returns an
    /// empty vec and allocates nothing.
    ///
    /// A unit collects them only when
    /// [`ExecutionContext::trace_per_step`] is true.
    fn drain_barriers(&mut self) -> Vec<crate::RetiredBarrier> {
        Vec::new()
    }

    /// Drain the code-coherence events of the last `run_until_yield`, in program order.
    ///
    /// The default returns an empty vec and allocates nothing.
    ///
    /// A unit collects them only when
    /// [`ExecutionContext::trace_per_step`] is true.
    fn drain_code_events(&mut self) -> Vec<crate::CodeEvent> {
        Vec::new()
    }

    /// Drain instruction-variant frequency data from profiling mode.
    fn drain_profile_insns(&mut self) -> Vec<(&'static str, u64)> {
        Vec::new()
    }

    /// Drain adjacent-pair frequency data from profiling mode.
    fn drain_profile_pairs(&mut self) -> Vec<((&'static str, &'static str), u64)> {
        Vec::new()
    }

    /// Notify the unit that guest memory in `[addr, addr+len)` was
    /// written by the commit pipeline.
    ///
    /// Any unit that caches decoded instructions, a translation-block
    /// index, a shadow PC ring, or anything else derived from guest
    /// code must override this to mark affected slots stale; the
    /// default no-op is correct only for units that derive nothing
    /// from guest code (synthetic / scenario units).
    fn invalidate_code(&mut self, _addr: u64, _len: u64) {}

    /// Whether this unit holds guest-code-derived state that needs invalidation.
    fn caches_code(&self) -> bool {
        false
    }

    /// Whether this unit is a PPE hardware thread, which shares the PPE's
    /// issue slots with the other PPE threads.
    ///
    /// The runtime gives such a unit's step the number of other PPE
    /// threads runnable at its start (`ExecutionContext::ppe_siblings`).
    fn shares_ppe_issue(&self) -> bool {
        false
    }

    /// The PPE hardware thread, 0 or 1, that this unit's last step ran
    /// on, or `None` for a unit that is not a PPE thread.
    fn ppe_thread(&self) -> Option<u8> {
        None
    }

    /// Whether this unit's thread is in problem state, `MSR[PR]` = 1, at
    /// the end of its last step. A processor thread that runs a title with
    /// no kernel is in problem state. A unit that is not a processor
    /// thread answers false.
    fn in_problem_state(&self) -> bool {
        false
    }

    /// The SRR0 and SRR1 that a system call interrupt of the `sc` at this
    /// unit's pc sets, or `None` for a unit that is not a processor thread.
    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        None
    }

    /// The registers at this unit's next instruction boundary, or `None`
    /// for a unit with no supervisor registers.
    ///
    /// The decrementer reads the later of two time bases:
    /// - the time base of the guest tick `tick`;
    /// - `time_base`, the highest time base that any unit read
    ///   ([`crate::ExecutionContext::time_base`]).
    fn boundary_registers(
        &self,
        _tick: cellgov_time::GuestTicks,
        _time_base: u64,
    ) -> Option<BoundaryRegisters> {
        None
    }

    /// The guest tick at which this unit's decrementer reaches 0, read as
    /// [`Self::boundary_registers`] reads it, or `None` for a unit with no
    /// supervisor registers.
    ///
    /// The tick is never before `tick`. A decrementer that is 0 or
    /// negative at the read gives `tick`.
    fn decrementer_zero(
        &self,
        _tick: cellgov_time::GuestTicks,
        _time_base: u64,
    ) -> Option<cellgov_time::GuestTicks> {
        None
    }

    /// Writes `value` to this unit's decrementer, as the hypervisor writes
    /// it before it returns to the thread, and returns whether the unit
    /// took it. A unit with no supervisor registers takes no write.
    ///
    /// The write holds at the time base that the thread reads at its next
    /// instruction boundary at `tick`; see [`Self::boundary_registers`].
    fn write_decrementer(
        &mut self,
        _value: u32,
        _tick: cellgov_time::GuestTicks,
        _time_base: u64,
    ) -> bool {
        false
    }

    /// Gives the thread the page table that `sdr1` names and the large
    /// page sizes that `lb` selects, as the hypervisor loads them, and
    /// returns whether the thread took them.
    ///
    /// `lb` is HID6\[LB\] as a 4-bit value, with LB bit 0 the most
    /// significant.
    /// The thread keeps its real mode limit and offset. A thread refuses
    /// values that name no page table or a reserved page size. A unit
    /// with no translation registers takes nothing.
    fn load_page_table(&mut self, _sdr1: u64, _lb: u8) -> bool {
        false
    }

    /// Whether [`Self::load_page_table`] takes values that name a page
    /// table and no reserved page size. A unit with no translation
    /// registers answers false.
    fn takes_page_table(&self) -> bool {
        false
    }

    /// Raises an external exception for the thread, as the hypervisor
    /// raises it, and returns whether the thread took it.
    ///
    /// The exception exists until [`Self::clear_external_exception`]. A
    /// unit with no supervisor registers takes nothing.
    fn raise_external_exception(&mut self) -> bool {
        false
    }

    /// Clears the thread's external exception, and returns whether the
    /// thread holds supervisor registers. A unit with none changes
    /// nothing.
    fn clear_external_exception(&mut self) -> bool {
        false
    }

    /// Raises a mediated external exception for the thread, as the
    /// hypervisor's LPCR\[MER\] = 1 does, and returns whether the thread
    /// took it.
    ///
    /// The exception exists until
    /// [`Self::clear_mediated_external_exception`]. A unit with no
    /// supervisor registers takes nothing.
    fn raise_mediated_external_exception(&mut self) -> bool {
        false
    }

    /// Clears the thread's mediated external exception, and returns
    /// whether the thread holds supervisor registers. A unit with none
    /// changes nothing.
    fn clear_mediated_external_exception(&mut self) -> bool {
        false
    }

    /// Moves the thread to its external interrupt vector after a mediated
    /// take, and returns whether the thread holds supervisor registers.
    ///
    /// The take leaves the thread at the interrupted instruction, and the
    /// hypervisor decides where it goes. A unit with no supervisor
    /// registers changes nothing.
    fn enter_mediated_external_vector(&mut self) -> bool {
        false
    }

    /// Returns the thread to the interrupted instruction after a mediated
    /// take, and returns whether the thread holds supervisor registers.
    ///
    /// The hypervisor's `hrfid` does this when it enters no vector. A unit
    /// with no supervisor registers changes nothing.
    fn resume_from_mediated_take(&mut self) -> bool {
        false
    }

    /// What this PPE thread's recent stalls at the issue point the PPE's
    /// threads share add to each instruction of another one.
    ///
    /// The runtime gives a PPE thread's step the largest of its runnable
    /// siblings' values (`ExecutionContext::ppe_sibling_pressure`), with
    /// the issue interval only from siblings that outrank it.
    fn ppe_issue_pressure(&self) -> PpeIssuePressure {
        PpeIssuePressure::NONE
    }

    /// The PPE thread whose [`PpeIssuePressure::derat`] entries this
    /// thread's last step took, or `None`.
    ///
    /// While no other PPE thread is runnable, the runtime gives this
    /// thread the entries of the named thread. This thread then reads as
    /// new only the lookups that the named thread makes after it wakes.
    fn ppe_derat_source(&self) -> Option<UnitId> {
        None
    }

    /// Hash of the unit's private memory the guest reads back, or `None`
    /// for a unit with none.
    ///
    /// An SPU's local store is such memory: a program computes in it,
    /// and two schedules can leave the committed memory equal and the
    /// local store different. Its signal-notification registers and
    /// outbound mailboxes are such memory too, because another processor
    /// writes or reads them. The schedule explorer folds this hash beside
    /// the committed-memory hash into the observable its verdict
    /// compares. Registers stay outside this hash.
    fn local_memory_hash(&self) -> Option<u64> {
        None
    }

    /// Return `(shadow_hits, shadow_misses)` for units with a
    /// predecoded instruction shadow; others report `(0, 0)`. A
    /// high miss ratio indicates fetches outside the shadowed
    /// region (e.g. PRX bodies) falling back to decode-on-fetch.
    fn shadow_stats(&self) -> (u64, u64) {
        (0, 0)
    }

    /// Snapshot the unit's current arch-neutral register state for
    /// diagnostic dumps (e.g. CLI `COMMIT_FAULT` formatters where the
    /// step did not produce a PC-side fault). Synthetic units leave
    /// this `None`; PPU / SPU implementations override to return the
    /// post-step register state.
    fn register_dump(&self) -> Option<crate::FaultRegisterDump> {
        None
    }

    /// The stopped state the unit's own instruction left it in, or
    /// `None`. An SPU reports it after a stop, a halt or an SPU error;
    /// other units never stop themselves this way.
    fn stop_registers(&self) -> Option<crate::StopRegisters> {
        None
    }

    /// Resume a unit that stopped itself, at the address its stopped
    /// state names. The unit becomes `Runnable` and its stopped state
    /// clears.
    ///
    /// # Errors
    ///
    /// [`crate::RestartError::NotStopped`] when the unit holds no
    /// stopped state.
    fn restart(&mut self) -> Result<(), crate::RestartError> {
        Err(crate::RestartError::NotStopped)
    }

    /// The `SPU_Status` word, or `None` for a unit without SPE
    /// problem-state registers.
    fn spu_status(&self) -> Option<u32> {
        None
    }

    /// The channel access the unit's last step stalled on, or `None`.
    /// The runtime reads it when the step yields
    /// [`crate::YieldReason::ChannelStall`], and a waker checks it so
    /// that only the channel's own producer wakes the unit.
    fn channel_stall(&self) -> Option<crate::ChannelStall> {
        None
    }

    /// The guest tick at which an event the unit's own clock raises ends
    /// its channel stall, or `None`. The runtime wakes a parked unit at
    /// that tick, since no other unit produces the event.
    fn event_deadline(&self) -> Option<cellgov_time::GuestTicks> {
        None
    }

    /// The line address the unit's local reservation register holds, or
    /// `None` when it holds none. The runtime compares it with the
    /// committed reservation table to find a reservation another
    /// unit's store cleared.
    fn local_reservation(&self) -> Option<u64> {
        None
    }

    /// The last time base the latest step read, or `None` when it read
    /// none. The runtime hands the highest such value to every later
    /// step, so one unit's read never falls below another's.
    fn time_base_read(&self) -> Option<u64> {
        None
    }

    /// Write `bytes` into the unit's local store at `lsa`: the landing of
    /// an MFC get the unit queued, which completes between its steps.
    ///
    /// # Errors
    ///
    /// [`crate::ProblemStateError::NoProblemState`] for a unit without a
    /// local store; [`crate::ProblemStateError::Refused`] when the range
    /// leaves the local store.
    fn land_local_store(
        &mut self,
        _lsa: u32,
        _bytes: &[u8],
    ) -> Result<(), crate::ProblemStateError> {
        Err(crate::ProblemStateError::NoProblemState)
    }

    /// Read `len` bytes of the unit's local store from `lsa`: the source
    /// of another unit's MFC get through the unit's alias.
    ///
    /// # Errors
    ///
    /// [`crate::ProblemStateError::NoProblemState`] for a unit without a
    /// local store.
    fn read_local_store(&self, _lsa: u32, _len: u32) -> Result<Vec<u8>, crate::ProblemStateError> {
        Err(crate::ProblemStateError::NoProblemState)
    }

    /// Start each list command that `view` no longer holds behind a fence or barrier.
    ///
    /// Returns the effects that queue the started lists. The runtime calls
    /// this after it lands transfers the unit issued, whatever the unit's
    /// state: the MFC runs its queue apart from the SPU.
    fn start_held_lists(&mut self, view: crate::MfcOrderingView) -> Vec<cellgov_effects::Effect> {
        let _ = view;
        Vec::new()
    }

    /// An `SPU_RunCntl` stop request. `waiting` says the unit waits on a
    /// blocked channel. A stopped unit stays as it is.
    ///
    /// # Errors
    ///
    /// [`crate::ProblemStateError::NoProblemState`] for a unit without
    /// SPE problem-state registers.
    fn request_stop(&mut self, waiting: bool) -> Result<(), crate::ProblemStateError> {
        let _ = waiting;
        Err(crate::ProblemStateError::NoProblemState)
    }

    /// Write `SPU_NPC`: the address a restart resumes at.
    ///
    /// # Errors
    ///
    /// - [`crate::ProblemStateError::NoProblemState`] for a unit without
    ///   SPE problem-state registers.
    /// - [`crate::ProblemStateError::Running`] while the unit runs.
    fn write_npc(&mut self, npc: u32) -> Result<(), crate::ProblemStateError> {
        let _ = npc;
        Err(crate::ProblemStateError::NoProblemState)
    }

    /// Write one signal-notification register, in the mode its
    /// configuration selects.
    ///
    /// # Errors
    ///
    /// [`crate::ProblemStateError::NoProblemState`] for a unit without
    /// SPE problem-state registers.
    fn write_signal(
        &mut self,
        register: crate::SignalNotifier,
        value: u32,
    ) -> Result<(), crate::ProblemStateError> {
        let _ = (register, value);
        Err(crate::ProblemStateError::NoProblemState)
    }

    /// Set whether one signal-notification register ORs the data
    /// written into it (`true`) or overwrites its contents (`false`).
    ///
    /// # Errors
    ///
    /// [`crate::ProblemStateError::NoProblemState`] for a unit without
    /// SPE problem-state registers.
    fn set_signal_logical_or(
        &mut self,
        register: crate::SignalNotifier,
        logical_or: bool,
    ) -> Result<(), crate::ProblemStateError> {
        let _ = (register, logical_or);
        Err(crate::ProblemStateError::NoProblemState)
    }

    /// Read `SPU_Out_Mbox`: the oldest message the unit wrote, which
    /// leaves the mailbox, or `None` when it is empty.
    ///
    /// # Errors
    ///
    /// [`crate::ProblemStateError::NoProblemState`] for a unit without
    /// SPE problem-state registers.
    fn read_out_mbox(&mut self) -> Result<Option<u32>, crate::ProblemStateError> {
        Err(crate::ProblemStateError::NoProblemState)
    }

    /// Connect `SPU_WrOutIntrMbox` to a reader outside the unit, as for a
    /// Raw SPU. A unit that is never connected refuses the channel.
    ///
    /// # Errors
    ///
    /// [`crate::ProblemStateError::NoProblemState`] for a unit without
    /// SPE problem-state registers.
    fn connect_out_intr_mbox(&mut self) -> Result<(), crate::ProblemStateError> {
        Err(crate::ProblemStateError::NoProblemState)
    }

    /// Read `SPU_Out_Intr_Mbox`: the message the unit wrote, which
    /// leaves the mailbox, or `None` when it is empty.
    ///
    /// # Errors
    ///
    /// [`crate::ProblemStateError::NoProblemState`] for a unit without
    /// SPE problem-state registers.
    fn read_out_intr_mbox(&mut self) -> Result<Option<u32>, crate::ProblemStateError> {
        Err(crate::ProblemStateError::NoProblemState)
    }

    /// Whether a write to `SPU_WrOutIntrMbox` sent an interrupt since
    /// the last call. The call clears the interrupt. A unit without SPE
    /// problem-state registers sends none.
    fn take_out_intr_mbox_interrupt(&mut self) -> bool {
        false
    }

    /// The unread outbound mailbox messages, or `None` for a unit without
    /// SPE problem-state registers. The messages stay in the mailboxes.
    fn out_mailboxes(&self) -> Option<crate::OutMailboxes> {
        None
    }
}

#[cfg(test)]
#[path = "tests/unit_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ppe_pressure_tests.rs"]
mod ppe_pressure_tests;

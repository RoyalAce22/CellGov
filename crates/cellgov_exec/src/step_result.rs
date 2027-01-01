//! Carries an execution unit's outcome and diagnostics to the commit pipeline.

use crate::yield_reason::YieldReason;
use cellgov_effects::FaultKind;
use cellgov_time::{Budget, InstructionCost};

/// Per-step local diagnostics surfaced by an execution unit.
///
/// Every field is optional; consumers must tolerate `None` and render
/// `<unknown>` rather than fabricating a value.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LocalDiagnostics {
    /// Program counter at yield.
    pub pc: Option<u64>,
    /// Caller return address at yield. Populated on
    /// `YieldReason::Syscall` so HLE / LV2 dispatch can attribute the
    /// call site without a downcast through the registry.
    pub lr: Option<u64>,
    /// LEV of the `sc` instruction, which the PPU reads from bit 26 alone.
    /// Set on `YieldReason::Syscall`:
    /// - 0 for an LV2 call, which a thread with no supervisor registers
    ///   yields;
    /// - 1 for a hypercall, which every thread yields from either
    ///   processor state.
    ///
    /// [PPC-Book1 p:26 s:2.4.2 System Call Instruction] LEV=0 user-mode kernel syscall path.
    /// [PPC-Book3 p:12 s:2.3.1] LEV=1 invokes the hypervisor; LEV>1 reserved.
    pub syscall_lev: Option<u8>,
    /// Effective address of the faulting access. An SPU fault on a
    /// local-store access carries the local-store address here, whole:
    /// the fault code's detail half cannot hold one.
    pub faulting_ea: Option<u64>,
    /// Real address of the faulting access. A PPU unit sets it only on
    /// an access that the machine performs and CellGov does not. Such an
    /// access reaches one of these places:
    ///
    /// - storage that CellGov does not model, such as a device's MMIO
    ///   registers;
    /// - a register word whose model refuses the access;
    /// - guest memory that a device owns, or that a write left with no
    ///   known value.
    pub faulting_ra: Option<u64>,
    /// Register snapshot at fault time. PPU units populate it on every
    /// fault. SPU units and synthetic units leave it `None`.
    pub fault_regs: Option<FaultRegisterDump>,
    /// What a PPU data storage or alignment fault records about its
    /// access. Its `faulting_ea` is then the first byte of that access,
    /// which is where the DAR points.
    pub data_access: Option<DataAccessFault>,
    /// The interrupt registers a PPE interrupt sets.
    ///
    /// A PPU unit sets it on:
    /// - a fault that is a PPE interrupt;
    /// - `YieldReason::InterruptBoundary`.
    ///
    /// A CellGov stop and an SPU fault leave it `None`.
    pub interrupt: Option<InterruptRecord>,
    /// The MFC command that stopped an SPU behind the area of a physical
    /// SPU. The runtime then drops the step and refuses every later one.
    pub mfc_refusal: Option<crate::RefusedMfcCommand>,
    /// The name of the PPU state that stopped a PPU unit because CellGov
    /// does not model it. The fault code does not hold the name.
    pub unmodelled_state: Option<&'static str>,
    /// The change of a PPU thread from supervisor state to problem state
    /// in the step, or `None` when the step has no such change.
    ///
    /// A step has at most one, because only an interrupt returns the thread
    /// to supervisor state, and it ends the step.
    pub problem_state_entry: Option<Box<ProblemStateEntry>>,
}

/// The registers of a PPU thread when an instruction sets MSR\[PR\] and the
/// thread enters a program. No instruction of the program ran yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProblemStateEntry {
    /// The address of the first instruction that the program runs.
    pub pc: u64,
    /// The stack pointer.
    pub r1: u64,
    /// The result register of a system call.
    pub r3: u64,
    /// The thread pointer of a program.
    pub r13: u64,
    /// The VSID of the segment that holds `r1`, or `None` when no SLB
    /// entry holds that segment.
    pub vsid: Option<u64>,
}

/// What the PPE's interrupt registers hold after a PPE interrupt.
///
/// The SRR1 field depends on the yield:
/// - On `YieldReason::Fault`, it holds only the cause bits. The thread
///   ends, and CellGov does not model the MSR copy.
/// - On `YieldReason::InterruptBoundary`, it holds the whole SRR1: the
///   cause bits and the MSR copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterruptRecord {
    /// The effective address of the interrupt vector. It names the class.
    pub vector: u64,
    /// SRR0: the instruction the interrupt addresses.
    pub srr0: u64,
    /// SRR1, as the type documentation describes.
    pub srr1: u64,
    /// DSISR, which the data storage and data segment interrupts set.
    pub dsisr: Option<u32>,
    /// DAR, which the data storage, data segment and alignment interrupts set.
    pub dar: Option<u64>,
}

/// The access a PPU data storage or alignment fault refused.
///
/// For an address outside all regions, CellGov reports a data storage interrupt with no translation.
/// The console can take the data segment interrupt there instead. That choice depends on LV2's
/// segment table, which CellGov does not model.
///
/// Facts: `hw.ppu.interrupt.dsisr_protection`, `hw.ppu.interrupt.dsisr_store`, `hw.ppu.interrupt.dsisr_translation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataAccessFault {
    /// The access was a store, `dcbz` or conditional store.
    pub store: bool,
    /// The label of the region that refused a store, or `None` when no
    /// region holds the refused byte or the fault is an alignment one.
    pub refused_by: Option<&'static str>,
}

/// PPU register snapshot at fault time.
///
/// It holds the register fields of the `PpuStateHash` fingerprint
/// (GPR + LR + CTR + XER + CR), without the reservation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaultRegisterDump {
    /// General-purpose registers r0..r31.
    pub gprs: [u64; 32],
    /// Link register.
    pub lr: u64,
    /// Count register.
    pub ctr: u64,
    /// PowerPC XER (SO/OV/CA carry across instructions).
    pub xer: u64,
    /// Condition register (8 4-bit fields).
    pub cr: u32,
}

impl LocalDiagnostics {
    /// Diagnostics with every field unset.
    #[inline]
    pub const fn empty() -> Self {
        Self {
            pc: None,
            lr: None,
            syscall_lev: None,
            faulting_ea: None,
            faulting_ra: None,
            fault_regs: None,
            data_access: None,
            interrupt: None,
            mfc_refusal: None,
            unmodelled_state: None,
            problem_state_entry: None,
        }
    }

    /// Diagnostics with only the program counter.
    #[inline]
    pub const fn with_pc(pc: u64) -> Self {
        Self {
            pc: Some(pc),
            lr: None,
            syscall_lev: None,
            faulting_ea: None,
            faulting_ra: None,
            fault_regs: None,
            data_access: None,
            interrupt: None,
            mfc_refusal: None,
            unmodelled_state: None,
            problem_state_entry: None,
        }
    }

    /// Diagnostics with the program counter and the faulting effective address.
    #[inline]
    pub const fn with_pc_ea(pc: u64, ea: u64) -> Self {
        Self {
            pc: Some(pc),
            lr: None,
            syscall_lev: None,
            faulting_ea: Some(ea),
            faulting_ra: None,
            fault_regs: None,
            data_access: None,
            interrupt: None,
            mfc_refusal: None,
            unmodelled_state: None,
            problem_state_entry: None,
        }
    }

    /// Diagnostics with the program counter and the link register.
    #[inline]
    pub const fn with_pc_lr(pc: u64, lr: u64) -> Self {
        Self {
            pc: Some(pc),
            lr: Some(lr),
            syscall_lev: None,
            faulting_ea: None,
            faulting_ra: None,
            fault_regs: None,
            data_access: None,
            interrupt: None,
            mfc_refusal: None,
            unmodelled_state: None,
            problem_state_entry: None,
        }
    }

    /// Diagnostics with the program counter, the link register and the syscall LEV field.
    #[inline]
    pub const fn with_pc_lr_syscall_lev(pc: u64, lr: u64, syscall_lev: u8) -> Self {
        Self {
            pc: Some(pc),
            lr: Some(lr),
            syscall_lev: Some(syscall_lev),
            faulting_ea: None,
            faulting_ra: None,
            fault_regs: None,
            data_access: None,
            interrupt: None,
            mfc_refusal: None,
            unmodelled_state: None,
            problem_state_entry: None,
        }
    }

    /// Diagnostics with the program counter, the faulting EA and a register dump.
    #[inline]
    pub const fn with_fault(pc: u64, ea: u64, regs: FaultRegisterDump) -> Self {
        Self {
            pc: Some(pc),
            lr: None,
            syscall_lev: None,
            faulting_ea: Some(ea),
            faulting_ra: None,
            fault_regs: Some(regs),
            data_access: None,
            interrupt: None,
            mfc_refusal: None,
            unmodelled_state: None,
            problem_state_entry: None,
        }
    }
}

/// Value returned by a single `run_until_yield` call.
///
/// # Invariants
///
/// - `fault.is_some()` iff `yield_reason == YieldReason::Fault`.
/// - `syscall_args.is_some()` iff `yield_reason == YieldReason::Syscall`.
///
/// Checked by [`ExecutionStepResult::is_well_formed`]; the runtime
/// routes fault attribution and HLE / LV2 dispatch on these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionStepResult {
    /// Why the unit yielded control.
    pub yield_reason: YieldReason,
    /// Work that the commit pipeline converts to [`cellgov_time::GuestTicks`].
    ///
    /// An SPU carries fractional ticks across steps. A step can cost zero, but a stream of steps must advance time.
    pub consumed_cost: InstructionCost,
    /// Per-step local diagnostics from the execution unit.
    pub local_diagnostics: LocalDiagnostics,
    /// Fault payload, present iff `yield_reason == YieldReason::Fault`.
    pub fault: Option<FaultKind>,
    /// Syscall number at index 0 and up to eight arguments in architecture order.
    ///
    /// The unit maps registers to this array.
    /// The runtime returns responses through its syscall-response table.
    pub syscall_args: Option<[u64; 9]>,
}

impl ExecutionStepResult {
    /// A step that yields for `reason` after it retires `cost`, with no
    /// diagnostics, fault or syscall arguments.
    ///
    /// `reason` must not be `YieldReason::Fault` or
    /// `YieldReason::Syscall`. A debug build panics on either.
    #[inline]
    pub fn yielded(reason: YieldReason, cost: InstructionCost) -> Self {
        let result = Self {
            yield_reason: reason,
            consumed_cost: cost,
            local_diagnostics: LocalDiagnostics::empty(),
            fault: None,
            syscall_args: None,
        };
        debug_assert!(result.is_well_formed(), "{reason:?} needs a payload");
        result
    }

    /// A step that yields for `reason` after it spends the whole
    /// `budget`, with no diagnostics, fault or syscall arguments.
    ///
    /// `reason` must not be `YieldReason::Fault` or
    /// `YieldReason::Syscall`. A debug build panics on either.
    #[inline]
    pub fn spent(reason: YieldReason, budget: Budget) -> Self {
        Self::yielded(reason, InstructionCost::new(budget.raw()))
    }

    /// A `YieldReason::Syscall` step that retires `cost` and carries
    /// `args`, with no diagnostics.
    #[inline]
    pub fn syscall(cost: InstructionCost, args: [u64; 9]) -> Self {
        let result = Self {
            yield_reason: YieldReason::Syscall,
            consumed_cost: cost,
            local_diagnostics: LocalDiagnostics::empty(),
            fault: None,
            syscall_args: Some(args),
        };
        debug_assert!(result.is_well_formed());
        result
    }

    /// Whether both struct-level invariants hold.
    #[inline]
    pub fn is_well_formed(&self) -> bool {
        let fault_ok = match (self.yield_reason, &self.fault) {
            (YieldReason::Fault, Some(_)) => true,
            (YieldReason::Fault, None) => false,
            (_, Some(_)) => false,
            (_, None) => true,
        };
        let syscall_ok = match (self.yield_reason, &self.syscall_args) {
            (YieldReason::Syscall, Some(_)) => true,
            (YieldReason::Syscall, None) => false,
            (_, Some(_)) => false,
            (_, None) => true,
        };
        fault_ok && syscall_ok
    }
}

#[cfg(test)]
#[path = "tests/step_result_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/step_result_constructor_tests.rs"]
mod constructor_tests;

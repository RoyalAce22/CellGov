//! Register updates that a unit takes from a handler that runs outside it.

/// The register number of a register write that gives LR; see
/// [`crate::ExecutionContext::register_writes`]. Numbers 0 to 31 give
/// the GPRs.
pub const LR_WRITE: u8 = 32;

/// The register number of a register write that gives CTR; see
/// [`crate::ExecutionContext::register_writes`].
pub const CTR_WRITE: u8 = 33;

/// The result that a compare instruction puts in a CR field.
///
/// [PPC-Book1 p:60 s:3.3.9] A compare sets one of the three leftmost bits of the CR field (LT, GT or EQ) and copies XER\[SO\] into the fourth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareResult {
    /// LT: the first operand is less than the second.
    Less,
    /// GT: the first operand is greater than the second.
    Greater,
    /// EQ: the operands are equal.
    Equal,
}

/// The CR fields that compares outside the unit set, which the unit
/// takes at its next step.
///
/// Index `i` is CR field `i`. A field that holds a result takes LT, GT
/// and EQ from it, and SO from the unit's XER\[SO\]. A field that holds
/// `None` keeps its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CompareFields(pub [Option<CompareResult>; 8]);

/// The SRR0 and SRR1 that a system call interrupt sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveRestore {
    /// The address of the instruction after the `sc`.
    pub srr0: u64,
    /// The MSR of the `sc`, with the interrupt's own bits cleared.
    pub srr1: u64,
}

/// The registers that a handler outside a unit reads when the unit's
/// thread takes an interrupt at its next instruction boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundaryRegisters {
    /// The address of the next instruction that the thread runs.
    pub pc: u64,
    /// The thread's MSR.
    pub msr: u64,
    /// The thread's decrementer at the time base of the read.
    pub dec: u32,
}

/// The path of the hypervisor that raises a direct external exception.
///
/// The path decides SRR1 bit 33 at the thread's external vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalRaiser {
    /// The return from a hypercall. SRR1 is the MSR that the `sc` saved.
    Return,
    /// The hypervisor's external interrupt handler. SRR1 is the HSRR1 of
    /// the interrupt that entered the handler.
    Handler,
}

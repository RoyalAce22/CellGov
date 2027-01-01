//! Guest fault codes the PPU unit yields in `FaultKind::Guest`.
//!
//! The high half names the class: one prefix per PPE interrupt, and one
//! per CellGov stop. The low half holds the class's detail.

use cellgov_diag::{Gap, System};
use cellgov_effects::FaultKind;
use strum::VariantArray;

use crate::instruction::PpuInstructionKind;

/// Instruction storage interrupt. The detail half is SRR1 bits 32:47.
pub const FAULT_INSTRUCTION_STORAGE: u32 = 0x0102_0000;
/// Data storage interrupt. The detail half is DSISR bits 0:15.
pub const FAULT_DATA_STORAGE: u32 = 0x0106_0000;
/// CellGov stop: a debug breakpoint fired at a user-requested PC.
pub const FAULT_DEBUG_BREAK: u32 = 0x0108_0000;
/// CellGov stop: a decoded instruction with no execution arm. The detail
/// half names its kind ([`unimplemented_kind`]).
pub const FAULT_UNIMPLEMENTED_INSN: u32 = 0x0109_0000;
/// Program interrupt. The detail half's high byte is SRR1 bits 40:47;
/// for a trap, its low byte is TO.
pub const FAULT_PROGRAM: u32 = 0x010A_0000;
/// Alignment interrupt.
pub const FAULT_ALIGNMENT: u32 = 0x010B_0000;
/// System call interrupt. No step stops with it. The detail half is LEV.
pub const FAULT_SYSTEM_CALL: u32 = 0x010F_0000;
/// Data segment interrupt. The detail half is DSISR bits 0:15.
pub const FAULT_DATA_SEGMENT: u32 = 0x0110_0000;
/// Instruction segment interrupt.
pub const FAULT_INSTRUCTION_SEGMENT: u32 = 0x0111_0000;
/// Floating-point unavailable interrupt.
pub const FAULT_FP_UNAVAILABLE: u32 = 0x0112_0000;
/// VXU unavailable interrupt.
pub const FAULT_VXU_UNAVAILABLE: u32 = 0x0113_0000;
/// CellGov stop: a state the interpreter's own invariants exclude.
pub const FAULT_INTERNAL: u32 = 0x0114_0000;
/// Machine check interrupt.
pub const FAULT_MACHINE_CHECK: u32 = 0x0115_0000;
/// CellGov stop: the processor entered the checkstop state.
pub const FAULT_CHECKSTOP: u32 = 0x0116_0000;
/// CellGov stop: a state the PPE runs that CellGov does not model. The
/// detail half is one of these:
/// - 0 for any other state;
/// - 1 for [`FAULT_UNMODELLED_STORAGE`];
/// - 2 for [`FAULT_DEVICE_OWNED_STORAGE`];
/// - 3 for [`FAULT_REFUSED_REGISTER`];
/// - 4 for [`FAULT_DEVICE_OWNED_TABLE`];
/// - 5 for [`FAULT_UNSOURCED_STORAGE`].
pub const FAULT_UNMODELLED: u32 = 0x0117_0000;
/// CellGov stop: an access reaches storage that the machine has and
/// CellGov does not model. The step's diagnostics hold the access's
/// effective and real addresses.
pub const FAULT_UNMODELLED_STORAGE: u32 = FAULT_UNMODELLED | 1;
/// CellGov stop: an access reaches a byte of guest memory that a device
/// owns, so its value is not known. The step's diagnostics hold the
/// access's effective and real addresses.
pub const FAULT_DEVICE_OWNED_STORAGE: u32 = FAULT_UNMODELLED | 2;
/// CellGov stop: an access reaches a register word that the memory
/// declares, and the word's model refuses the access. The step's
/// diagnostics hold the access's effective and real addresses.
pub const FAULT_REFUSED_REGISTER: u32 = FAULT_UNMODELLED | 3;
/// CellGov stop: a table search reads half of a page table entry group,
/// and a device owns a byte of that half, so CellGov does not know the
/// half's value. The step's diagnostics hold the real address of that
/// byte.
pub const FAULT_DEVICE_OWNED_TABLE: u32 = FAULT_UNMODELLED | 4;
/// CellGov stop: an access or a fetch reaches a byte of guest memory whose
/// value no source gives. The step's diagnostics hold the effective and real
/// addresses of that byte.
pub const FAULT_UNSOURCED_STORAGE: u32 = FAULT_UNMODELLED | 5;

/// The class half of a fault code.
const CLASS_MASK: u32 = 0xFFFF_0000;

/// The part that CellGov does not model behind a PPU fault, or `None` for a
/// code of another cause.
///
/// The code of [`crate::exec::PpuFault::Unmodelled`] does not hold the name of
/// the state. The step's diagnostics hold it.
pub fn fault_gap(fault: FaultKind) -> Option<Gap> {
    let FaultKind::Guest(code) = fault else {
        return None;
    };
    const OWNED: Gap = Gap::not_modelled(System::Memory, "the value of a byte that a device owns");
    Some(match code {
        FAULT_UNMODELLED => Gap::not_modelled(System::Ppu, "a PPU state"),
        FAULT_UNMODELLED_STORAGE => {
            Gap::not_modelled(System::Memory, "the storage at a real address")
        }
        FAULT_DEVICE_OWNED_STORAGE => OWNED,
        FAULT_DEVICE_OWNED_TABLE => OWNED.when("a page table search reads it"),
        FAULT_REFUSED_REGISTER => {
            Gap::not_modelled(System::Mmio, "this form of access to a device register")
        }
        FAULT_UNSOURCED_STORAGE => Gap::not_modelled(
            System::Memory,
            "the value of a byte that a hypercall left in memory",
        ),
        code => Gap::not_modelled(System::Ppu, unimplemented_kind(code)?.into()),
    })
}

/// The class a PPU fault code names: a PPE interrupt, with the program
/// interrupt split by its reason, or a CellGov stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, VariantArray)]
pub enum PpuFaultClass {
    /// Machine check interrupt.
    MachineCheck,
    /// Instruction storage interrupt.
    InstructionStorage,
    /// Instruction segment interrupt.
    InstructionSegment,
    /// Data storage interrupt.
    DataStorage,
    /// Data segment interrupt.
    DataSegment,
    /// Alignment interrupt.
    Alignment,
    /// Floating-point enabled program interrupt.
    ProgramFpEnabled,
    /// Illegal-instruction program interrupt.
    ProgramIllegal,
    /// Privileged-instruction program interrupt.
    ProgramPrivileged,
    /// Trap program interrupt.
    ProgramTrap,
    /// Floating-point unavailable interrupt.
    FpUnavailable,
    /// VXU unavailable interrupt.
    VxuUnavailable,
    /// System call interrupt. No step stops with it.
    SystemCall,
    /// CellGov stop: a decoded instruction with no execution arm.
    Unimplemented,
    /// CellGov stop: a debug breakpoint.
    DebugBreak,
    /// CellGov stop: a state the interpreter's invariants exclude.
    Internal,
    /// CellGov stop: the processor entered the checkstop state.
    Checkstop,
    /// CellGov stop: a state the PPE runs that CellGov does not model.
    Unmodelled,
}

impl PpuFaultClass {
    /// The class `code` names, or `None` for a code no PPU fault yields.
    pub fn of_code(code: u32) -> Option<Self> {
        let class = match code & CLASS_MASK {
            FAULT_MACHINE_CHECK => Self::MachineCheck,
            FAULT_INSTRUCTION_STORAGE => Self::InstructionStorage,
            FAULT_INSTRUCTION_SEGMENT => Self::InstructionSegment,
            FAULT_DATA_STORAGE => Self::DataStorage,
            FAULT_DATA_SEGMENT => Self::DataSegment,
            FAULT_ALIGNMENT => Self::Alignment,
            FAULT_PROGRAM => return program_reason(code),
            FAULT_FP_UNAVAILABLE => Self::FpUnavailable,
            FAULT_VXU_UNAVAILABLE => Self::VxuUnavailable,
            FAULT_SYSTEM_CALL => Self::SystemCall,
            FAULT_UNIMPLEMENTED_INSN => Self::Unimplemented,
            FAULT_DEBUG_BREAK => Self::DebugBreak,
            FAULT_INTERNAL => Self::Internal,
            FAULT_CHECKSTOP => Self::Checkstop,
            FAULT_UNMODELLED => Self::Unmodelled,
            _ => return None,
        };
        Some(class)
    }

    /// Whether the class is a PPE interrupt; the other classes are CellGov
    /// stops.
    pub fn is_interrupt(self) -> bool {
        !matches!(
            self,
            Self::Unimplemented
                | Self::DebugBreak
                | Self::Internal
                | Self::Checkstop
                | Self::Unmodelled
        )
    }
}

/// The program-interrupt reason a [`FAULT_PROGRAM`] code's detail names.
/// A code a fault yields sets exactly one reason bit.
fn program_reason(code: u32) -> Option<PpuFaultClass> {
    use cellgov_ps3_abi::hw::ppu_interrupt as irq;
    let reason = u64::from((code >> 8) & 0xFF) << 16;
    match reason {
        irq::SRR1_PROGRAM_FP_ENABLED => Some(PpuFaultClass::ProgramFpEnabled),
        irq::SRR1_PROGRAM_ILLEGAL => Some(PpuFaultClass::ProgramIllegal),
        irq::SRR1_PROGRAM_PRIVILEGED => Some(PpuFaultClass::ProgramPrivileged),
        irq::SRR1_PROGRAM_TRAP => Some(PpuFaultClass::ProgramTrap),
        _ => None,
    }
}

/// The index a [`FAULT_UNIMPLEMENTED_INSN`] code carries for `kind`: its
/// position in [`PpuInstructionKind::VARIANTS`].
pub(crate) fn kind_index(kind: PpuInstructionKind) -> u16 {
    kind as u16
}

/// The instruction kind a [`FAULT_UNIMPLEMENTED_INSN`] code names, or
/// `None` for a code of another class or an index past the last kind.
pub fn unimplemented_kind(code: u32) -> Option<PpuInstructionKind> {
    if code & CLASS_MASK != FAULT_UNIMPLEMENTED_INSN {
        return None;
    }
    PpuInstructionKind::VARIANTS
        .get((code & 0xFFFF) as usize)
        .copied()
}

#[cfg(test)]
#[path = "tests/fault_codes_tests.rs"]
mod tests;

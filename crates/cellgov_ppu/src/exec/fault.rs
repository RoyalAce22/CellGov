//! The PPE interrupts a PPU thread can take, and CellGov's own stops.
//!
//! [CBE-Handbook p:240 s:9.2] Table 9-1 lists the interrupts an instruction can cause.
//! [CBE-Handbook p:238 s:9.2] On the PPE every one of them is precise.

use cellgov_exec::{DataAccessFault, InterruptRecord, LocalDiagnostics};
use cellgov_ps3_abi::hw::ppu_interrupt as irq;

use crate::fault_codes::{
    kind_index, PpuFaultClass, FAULT_ALIGNMENT, FAULT_CHECKSTOP, FAULT_DATA_SEGMENT,
    FAULT_DATA_STORAGE, FAULT_DEBUG_BREAK, FAULT_DEVICE_OWNED_STORAGE, FAULT_DEVICE_OWNED_TABLE,
    FAULT_FP_UNAVAILABLE, FAULT_INSTRUCTION_SEGMENT, FAULT_INSTRUCTION_STORAGE, FAULT_INTERNAL,
    FAULT_MACHINE_CHECK, FAULT_PROGRAM, FAULT_REFUSED_REGISTER, FAULT_SYSTEM_CALL,
    FAULT_UNIMPLEMENTED_INSN, FAULT_UNMODELLED, FAULT_UNMODELLED_STORAGE, FAULT_UNSOURCED_STORAGE,
    FAULT_VXU_UNAVAILABLE,
};
use crate::instruction::PpuInstructionKind;

/// Why a PPU thread stopped: a PPE interrupt, or a point where CellGov
/// cannot go on.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PpuFault {
    /// The instruction causes a PPE interrupt.
    #[error(transparent)]
    Interrupt(#[from] PpuInterrupt),
    /// Decoded instruction with no execution arm.
    #[error("PPU unimplemented instruction: {mnemonic}")]
    UnimplementedInstruction {
        /// The decoded instruction's kind; the guest code carries its index.
        kind: PpuInstructionKind,
        /// The decoded instruction's mnemonic.
        mnemonic: &'static str,
    },
    /// A debug breakpoint fired at a user-requested PC.
    #[error("PPU debug break")]
    DebugBreak,
    /// A state the interpreter's own invariants exclude. The payload
    /// names the invariant.
    #[error("PPU internal stop: {0}")]
    Internal(&'static str),
    /// The processor enters the checkstop state: an access reaches a real
    /// address that no region or unmodelled span holds, and the access is
    /// not a caching-inhibited load with MSR\[ME\] = 1.
    ///
    /// [PPC-Book3 p:66 s:5.5.2] With MSR\[ME\] = 0 a machine check enters the checkstop state, which suspends instruction processing, and an access to a storage location that does not exist may also enter it.
    /// [CBE-Handbook p:247 s:9.5.2] The PPE's one machine check source is a data error on a caching-inhibited load.
    #[error("PPU checkstop: an access reached a real address no storage holds")]
    Checkstop,
    /// A state the PPE runs that CellGov does not model. The payload
    /// names it.
    #[error("the PPU state: {0}")]
    Unmodelled(&'static str),
    /// An access reaches a real address whose storage the machine has
    /// and CellGov does not model, such as a device's MMIO registers.
    /// The memory declares that storage
    /// ([`cellgov_mem::GuestMemory::is_unmodelled`]). The PPE performs the
    /// access, so it takes neither the checkstop nor the machine check.
    #[error("a PPU access to the storage at EA 0x{ea:016x}, real 0x{ra:x}")]
    UnmodelledStorage {
        /// The effective address of the first byte that the access
        /// reaches in that storage.
        ea: u64,
        /// The real address of that byte.
        ra: u64,
    },
    /// An access reaches a byte of guest memory that a device owns
    /// ([`cellgov_mem::RegisterOwned`]). The device writes the byte with no
    /// guest instruction behind the write, so CellGov does not know its
    /// value. The PPE performs the access, so it takes no interrupt.
    #[error("PPU access to a byte a device owns: EA 0x{ea:016x}, real 0x{ra:x}")]
    DeviceOwnedStorage {
        /// The effective address of the first owned byte of the access.
        ea: u64,
        /// The real address of that byte.
        ra: u64,
    },
    /// A table search reads half of a page table entry group, and a
    /// device owns a byte of that half ([`cellgov_mem::RegisterOwned`]).
    /// The PPE performs the read, so it takes no checkstop. CellGov does
    /// not know the half's value. The read has a real address and no
    /// effective address.
    #[error("PPU table search reads a byte a device owns: real 0x{ra:x}")]
    DeviceOwnedTable {
        /// The real address of the first owned byte of the half.
        ra: u64,
    },
    /// An access reaches a register word that the memory declares
    /// ([`cellgov_mem::GuestMemory::register_word`]), and the word's
    /// model refuses it. The model refuses each of these accesses:
    /// - a load whose instruction is not a reader of the word, or that
    ///   keeps a bit the model does not know;
    /// - a store that is not one whole aligned word, that is a
    ///   conditional store, or that the memory does not accept for the
    ///   word ([`cellgov_mem::GuestMemory::register_store_accepted`]).
    ///
    /// Each refusal is a stop of CellGov's own. On the console, an
    /// instruction that the PPE does not run in caching-inhibited storage,
    /// such as `lwarx`, takes the alignment interrupt instead. lv1 maps
    /// each register page as caching-inhibited, so only a cacheable mapping
    /// leads to this stop for such an instruction. For each other refused
    /// access, CellGov does not model the console's result. Among these, an
    /// access of another size than the word is one that the 4.93 kernel's
    /// drivers never make, and that the USB controller specifications tell
    /// software not to make.
    ///
    /// [CBE-Handbook p:208 s:8.4.1.1] The instruction defines the length of a caching-inhibited load or store on the bus.
    /// [OHCI p:108 s:7] Software should read and write each OHCI register as a Dword.
    /// [EHCI p:17 s:2.3] Software should read and write the EHCI operational registers with DWord accesses only.
    /// [CBE-Handbook p:253 s:9.5.8] A conditional store, `lwarx` or `lwa` in caching-inhibited storage takes the alignment interrupt.
    ///
    /// Facts: `hw.ohci.register_space.access_size`,
    /// `hw.ehci.register_space.access_size`,
    /// `hw.audio_output.driver_functions.access_size`,
    /// `lv1.memory.write_htab_io_default_wimg`.
    #[error("PPU access that a register word's model refuses: EA 0x{ea:016x}, real 0x{ra:x}")]
    RefusedRegister {
        /// The effective address of the first byte of the access in the
        /// word.
        ea: u64,
        /// The real address of that byte.
        ra: u64,
    },
    /// An access or a fetch reaches a byte of guest memory whose value no
    /// source gives ([`cellgov_mem::GuestMemory::mark_unsourced`]). The PPE
    /// performs the access, so it takes no interrupt.
    #[error("the value of the byte that a PPU access reaches: EA 0x{ea:016x}, real 0x{ra:x}")]
    UnsourcedStorage {
        /// The effective address of the first unsourced byte of the access.
        ea: u64,
        /// The real address of that byte.
        ra: u64,
    },
}

/// A PPE interrupt that a PPU thread's instruction causes, with its cause
/// fields.
///
/// On a thread with no supervisor registers every one of them ends the
/// thread, except [`Self::SystemCall`], which no step stops with. A
/// thread with supervisor registers takes each one at the kernel's
/// vector, except [`Self::MachineCheck`] and `sc` with LEV = 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PpuInterrupt {
    /// A caching-inhibited load, with MSR\[ME\] = 1, whose translation
    /// reaches a real address that no region or unmodelled span holds.
    /// Only a thread with supervisor registers translates. Every other
    /// access to such an address is a [`PpuFault::Checkstop`].
    ///
    /// A thread with supervisor registers also stops, because the 4.93
    /// kernel's machine check vector loops on itself.
    ///
    /// The machine check is the imprecise form:
    /// - both hardware threads take it, and neither thread can recover;
    /// - the thread that made the load sees an interrupt that the load
    ///   caused.
    ///
    /// [PPC-Book3 p:66 s:5.5.2] An access to a storage location that does not exist causes a machine check, or the checkstop state when MSR\[ME\] = 0.
    /// [CBE-Handbook p:247 s:9.5.2] The PPE takes the machine check for a data error on a caching-inhibited load, such as one to a nonexistent memory address.
    ///
    /// Facts: `topic:hw.ppu.ppuinterrupt_machinecheck`.
    #[error("PPU machine check: the access reaches a real address no storage holds")]
    MachineCheck,
    /// A load or store whose address no region holds, that a region
    /// refuses, or that translation refuses.
    ///
    /// On a thread with no supervisor registers, an address no region
    /// holds takes this interrupt with no translation found. The console
    /// can take the data segment interrupt there instead. That choice
    /// depends on LV2's segment table, and CellGov does not model it.
    #[error("PPU data storage interrupt at EA 0x{ea:016x}")]
    DataStorage {
        /// The first byte of the refused access: the DAR.
        ea: u64,
        /// The access was a store, `dcbz` or conditional store.
        store: bool,
        /// Storage protection refused the access; otherwise the access
        /// found no translation.
        protection: bool,
    },
    /// A load or store that matches the thread's data address breakpoint.
    /// It is a data storage interrupt. Only a thread with supervisor
    /// registers has a breakpoint.
    ///
    /// [PPC-Book3 p:67 s:5.5.3] The DAR is undefined for a breakpoint match. CellGov sets it to the EA of the instruction.
    /// [AltiVec-PEM p:5-9 s:5.3] A breakpoint match sets the DAR to an address from the word at the instruction's EA to the last byte of the word or doubleword of the match.
    #[error("PPU data address breakpoint match at EA 0x{ea:016x}")]
    DataBreakpoint {
        /// The effective address of the instruction: the DAR.
        ea: u64,
        /// The access was a store or conditional store.
        store: bool,
    },
    /// An access whose segment has no SLB entry. Only a thread with
    /// supervisor registers translates through the SLB; a thread
    /// without them takes [`Self::DataStorage`] instead.
    #[error("PPU data segment interrupt at EA 0x{ea:016x}")]
    DataSegment {
        /// The first byte of the refused access: the DAR.
        ea: u64,
        /// The access was a store or `dcbz`.
        store: bool,
    },
    /// A fetch from an address no region holds, from a mapped address
    /// that holds no code, or that translation refuses.
    #[error("PPU instruction storage interrupt")]
    InstructionStorage {
        /// The fetch address is in storage the PPE cannot run:
        ///
        /// - a mapped address that holds no code;
        /// - a no-execute page or segment;
        /// - a guarded page.
        no_execute: bool,
        /// Storage protection refused the fetch. When neither field is
        /// set, the fetch found no translation.
        protection: bool,
    },
    /// A fetch whose segment has no SLB entry. Only a thread with
    /// supervisor registers translates through the SLB.
    #[error("PPU instruction segment interrupt")]
    InstructionSegment,
    /// An access the PPE refuses to perform at its address.
    #[error("PPU alignment interrupt at EA 0x{ea:016x}")]
    Alignment {
        /// The access's effective address: the DAR.
        ea: u64,
        /// The access was a store, `dcbz` or conditional store.
        store: bool,
    },
    /// A program interrupt and its one cause.
    #[error("PPU program interrupt: {0}")]
    Program(ProgramCause),
    /// A floating-point instruction with MSR\[FP\] = 0. Only a thread
    /// with supervisor registers has an MSR. The console's LV2 kernel
    /// resumes a thread with FP clear. The thread thus takes this
    /// interrupt at its first floating-point instruction after a switch,
    /// as the `ppu_lazy_unit_switch` console capture shows.
    ///
    /// [PPC-Book3 p:72 s:5.5.10] Floating-point unavailable needs MSR\[FP\] = 0, which only privileged code sets.
    #[error("PPU floating-point unavailable interrupt")]
    FpUnavailable,
    /// A vector instruction with MSR\[VXU\] = 0. The console's LV2 kernel
    /// resumes a thread with VXU clear, as [`Self::FpUnavailable`]
    /// describes for FP.
    ///
    /// SRR0 holds the vector instruction itself, because the processor
    /// attempts it next and it cannot run.
    ///
    /// [CBE-Handbook p:258 s:9.5.15] VXU unavailable needs MSR\[VXU\] = 0, and SRR0 holds the instruction the processor would have attempted to execute next.
    #[error("PPU VXU unavailable interrupt")]
    VxuUnavailable,
    /// The system call interrupt of an `sc`. No step stops with it. It
    /// gives the interrupt record of two yields of an `sc`:
    /// - LEV = 1 on any thread: a hypercall, whose SRR0 and SRR1 cause
    ///   bits it gives;
    /// - any other LEV on a thread with supervisor registers: the system
    ///   call interrupt at the kernel's vector.
    ///
    /// Any other LEV on a thread with no supervisor registers yields an
    /// LV2 call, which carries no interrupt record.
    ///
    /// [PPC-Book3 p:12 s:2.3.1] `sc` with LEV = 1 invokes the hypervisor, even from problem state, and the architecture calls that a programming error.
    /// [CBE-Handbook p:256 s:9.5.13] On the PPE, LEV = 1 sets MSR\[HV\].
    #[error("PPU system call interrupt: sc with LEV = {lev}")]
    SystemCall {
        /// The `sc` instruction's LEV field.
        lev: u8,
    },
}

/// The cause of a program interrupt.
///
/// [CBE-Handbook p:254 s:9.5.9] The PPE takes every program-interrupt cause the architecture lists, plus a reserved SPR and the invalid forms of load and store with update, load multiple and load string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProgramCause {
    /// An enabled floating-point exception. CellGov does not raise it: a
    /// game process runs with MSR\[FE0\] = MSR\[FE1\] = 0, which ignores
    /// exceptions.
    #[error("floating-point enabled exception")]
    FpEnabled,
    /// An illegal instruction: an instruction the PPE does not
    /// implement, a reserved encoding, or an invalid form. The payload
    /// names the instruction.
    ///
    /// [PPC-Book1 p:13 s:1.9.2] An invalid form either invokes the system illegal instruction error handler or yields boundedly undefined results. CellGov takes the handler arm so both build profiles refuse the form the same way.
    /// [PPC-Book1 p:14 s:1.10] An optional instruction the implementation does not provide invokes the system illegal instruction error handler.
    #[error("illegal instruction {0}")]
    Illegal(&'static str),
    /// An instruction that needs privileged or hypervisor state. The
    /// payload names the instruction.
    #[error("privileged instruction {0} in problem state")]
    Privileged(&'static str),
    /// A trap whose TO-selected condition held.
    ///
    /// [PPC-Book1 p:62 s:3.3.10 Fixed-Point Trap Instructions] tw/td invoke the system trap handler when any TO-selected condition holds.
    #[error("trap (TO=0x{to:02x})")]
    Trap {
        /// The trap instruction's TO field.
        to: u8,
    },
}

impl ProgramCause {
    /// The one SRR1 cause bit this cause sets; bit 47 stays clear,
    /// because SRR0 addresses the instruction that caused it.
    fn srr1(self) -> u64 {
        match self {
            Self::FpEnabled => irq::SRR1_PROGRAM_FP_ENABLED,
            Self::Illegal(_) => irq::SRR1_PROGRAM_ILLEGAL,
            Self::Privileged(_) => irq::SRR1_PROGRAM_PRIVILEGED,
            Self::Trap { .. } => irq::SRR1_PROGRAM_TRAP,
        }
    }
}

impl PpuInterrupt {
    /// The data storage interrupt for a load or store that memory
    /// refused, or `None` for an error no load or store reports.
    pub fn data_storage(error: &cellgov_mem::MemError, store: bool) -> Option<Self> {
        let (ea, protection) = match error {
            cellgov_mem::MemError::Unmapped(ctx) => (ctx.addr, false),
            cellgov_mem::MemError::ReservedWrite { addr, .. } => (*addr, true),
            _ => return None,
        };
        Some(Self::DataStorage {
            ea,
            store,
            protection,
        })
    }

    /// Whether the fetch of the instruction that caused the interrupt
    /// read its word. Only the instruction storage and instruction
    /// segment interrupts refuse the fetch itself.
    pub(crate) fn fetched_word(&self) -> bool {
        !matches!(
            self,
            Self::InstructionStorage { .. } | Self::InstructionSegment
        )
    }

    /// The effective address of the interrupt vector.
    fn vector(&self) -> u64 {
        match self {
            Self::MachineCheck => irq::VECTOR_MACHINE_CHECK,
            Self::DataStorage { .. } | Self::DataBreakpoint { .. } => irq::VECTOR_DATA_STORAGE,
            Self::DataSegment { .. } => irq::VECTOR_DATA_SEGMENT,
            Self::InstructionStorage { .. } => irq::VECTOR_INSTRUCTION_STORAGE,
            Self::InstructionSegment => irq::VECTOR_INSTRUCTION_SEGMENT,
            Self::Alignment { .. } => irq::VECTOR_ALIGNMENT,
            Self::Program(_) => irq::VECTOR_PROGRAM,
            Self::FpUnavailable => irq::VECTOR_FP_UNAVAILABLE,
            Self::VxuUnavailable => irq::VECTOR_VXU_UNAVAILABLE,
            Self::SystemCall { .. } => irq::VECTOR_SYSTEM_CALL,
        }
    }

    /// The SRR1 cause bits the interrupt sets.
    fn srr1(&self) -> u64 {
        match self {
            // [PPC-Book3 p:68 s:5.5.5] No translation found sets SRR1 bit 33, a fetch from no-execute or guarded storage bit 35, and a fetch storage protection refuses bit 36.
            Self::InstructionStorage {
                no_execute,
                protection,
            } => match (no_execute, protection) {
                (false, false) => irq::SRR1_FETCH_NOT_FOUND,
                (true, _) => irq::SRR1_FETCH_NO_EXECUTE,
                (false, true) => irq::SRR1_FETCH_PROTECTION,
            },
            Self::Program(cause) => cause.srr1(),
            _ => 0,
        }
    }

    /// The DSISR the interrupt sets, for the interrupts that set it.
    ///
    /// [CBE-Handbook p:253 s:9.5.8] The PPE does not modify DSISR on an alignment interrupt.
    fn dsisr(&self) -> Option<u32> {
        let store_bit = |store: bool| if store { irq::DSISR_STORE } else { 0 };
        match *self {
            Self::DataStorage {
                store, protection, ..
            } => {
                let cause = if protection {
                    irq::DSISR_PROTECTION
                } else {
                    irq::DSISR_NOT_FOUND
                };
                Some(cause | store_bit(store))
            }
            Self::DataBreakpoint { store, .. } => Some(irq::DSISR_BREAKPOINT | store_bit(store)),
            Self::DataSegment { store, .. } => Some(irq::DSISR_SEGMENT | store_bit(store)),
            _ => None,
        }
    }

    /// The DAR the interrupt sets, for the interrupts that set it.
    fn dar(&self) -> Option<u64> {
        match *self {
            Self::DataStorage { ea, .. }
            | Self::DataBreakpoint { ea, .. }
            | Self::DataSegment { ea, .. } => Some(ea),
            // [PPC-Book3 p:70 s:5.5.8] An alignment interrupt sets DAR to the access's EA.
            Self::Alignment { ea, .. } => Some(ea),
            _ => None,
        }
    }

    /// Whether the access the interrupt refused was a store, for the
    /// interrupts that refuse an access.
    fn store(&self) -> Option<bool> {
        match *self {
            Self::DataStorage { store, .. }
            | Self::DataBreakpoint { store, .. }
            | Self::DataSegment { store, .. }
            | Self::Alignment { store, .. } => Some(store),
            _ => None,
        }
    }

    /// The interrupt registers after the instruction at `pc` takes the
    /// interrupt. SRR1 holds the cause bits only.
    pub(crate) fn record(&self, pc: u64) -> InterruptRecord {
        // [PPC-Book3 p:12 s:2.3.1] A system call interrupt sets SRR0 to the instruction after `sc`.
        // Every other class sets SRR0 to the instruction that caused it.
        let srr0 = match self {
            Self::SystemCall { .. } => pc.wrapping_add(4),
            _ => pc,
        };
        InterruptRecord {
            vector: self.vector(),
            srr0,
            srr1: self.srr1(),
            dsisr: self.dsisr(),
            dar: self.dar(),
        }
    }

    fn class(&self) -> PpuFaultClass {
        match self {
            Self::MachineCheck => PpuFaultClass::MachineCheck,
            Self::DataStorage { .. } | Self::DataBreakpoint { .. } => PpuFaultClass::DataStorage,
            Self::DataSegment { .. } => PpuFaultClass::DataSegment,
            Self::InstructionStorage { .. } => PpuFaultClass::InstructionStorage,
            Self::InstructionSegment => PpuFaultClass::InstructionSegment,
            Self::Alignment { .. } => PpuFaultClass::Alignment,
            Self::Program(ProgramCause::FpEnabled) => PpuFaultClass::ProgramFpEnabled,
            Self::Program(ProgramCause::Illegal(_)) => PpuFaultClass::ProgramIllegal,
            Self::Program(ProgramCause::Privileged(_)) => PpuFaultClass::ProgramPrivileged,
            Self::Program(ProgramCause::Trap { .. }) => PpuFaultClass::ProgramTrap,
            Self::FpUnavailable => PpuFaultClass::FpUnavailable,
            Self::VxuUnavailable => PpuFaultClass::VxuUnavailable,
            Self::SystemCall { .. } => PpuFaultClass::SystemCall,
        }
    }

    /// The guest fault code: the class prefix and the class's detail.
    fn guest_code(&self) -> u32 {
        let dsisr_high = |i: &Self| i.dsisr().map_or(0, |d| d >> 16);
        match *self {
            Self::MachineCheck => FAULT_MACHINE_CHECK,
            Self::DataStorage { .. } | Self::DataBreakpoint { .. } => {
                FAULT_DATA_STORAGE | dsisr_high(self)
            }
            Self::DataSegment { .. } => FAULT_DATA_SEGMENT | dsisr_high(self),
            Self::InstructionStorage { .. } => {
                FAULT_INSTRUCTION_STORAGE | (self.srr1() >> 16) as u32
            }
            Self::InstructionSegment => FAULT_INSTRUCTION_SEGMENT,
            Self::Alignment { .. } => FAULT_ALIGNMENT,
            Self::Program(cause) => {
                let to = match cause {
                    ProgramCause::Trap { to } => u32::from(to),
                    _ => 0,
                };
                FAULT_PROGRAM | ((cause.srr1() >> 8) as u32 & 0xFF00) | (to & 0xFF)
            }
            Self::FpUnavailable => FAULT_FP_UNAVAILABLE,
            Self::VxuUnavailable => FAULT_VXU_UNAVAILABLE,
            Self::SystemCall { lev } => FAULT_SYSTEM_CALL | u32::from(lev),
        }
    }
}

impl PpuFault {
    /// An illegal-instruction program interrupt for the instruction `name`.
    pub fn illegal(name: &'static str) -> Self {
        Self::Interrupt(PpuInterrupt::Program(ProgramCause::Illegal(name)))
    }

    /// The illegal-instruction program interrupt for a word that decodes
    /// to no instruction.
    pub fn unrecognized_word() -> Self {
        Self::illegal("unrecognized word")
    }

    /// A privileged-instruction program interrupt for the instruction `name`.
    pub fn privileged(name: &'static str) -> Self {
        Self::Interrupt(PpuInterrupt::Program(ProgramCause::Privileged(name)))
    }

    /// A trap program interrupt with the trap's TO field.
    pub fn trap(to: u8) -> Self {
        Self::Interrupt(PpuInterrupt::Program(ProgramCause::Trap { to }))
    }

    /// An alignment interrupt on the access at `ea`.
    pub fn alignment(ea: u64, store: bool) -> Self {
        Self::Interrupt(PpuInterrupt::Alignment { ea, store })
    }

    /// Fills the fault fields of `diag` for this fault at `pc`: the EA
    /// of the fault, the refused access and the interrupt registers.
    ///
    /// These stops fill only the EA and the real address:
    /// - an access to unmodelled storage;
    /// - an access to a byte that a device owns;
    /// - an access that a register word's model refuses;
    /// - an access to an unsourced byte.
    ///
    /// A table search's read of a byte that a device owns fills only the
    /// real address. A state that CellGov does not model fills only its
    /// name. Every other CellGov stop fills none.
    pub fn annotate(&self, pc: u64, diag: &mut LocalDiagnostics) {
        if let Self::Unmodelled(state) = *self {
            diag.unmodelled_state = Some(state);
            return;
        }
        if let Self::UnmodelledStorage { ea, ra }
        | Self::DeviceOwnedStorage { ea, ra }
        | Self::RefusedRegister { ea, ra }
        | Self::UnsourcedStorage { ea, ra } = *self
        {
            diag.faulting_ea = Some(ea);
            diag.faulting_ra = Some(ra);
            return;
        }
        if let Self::DeviceOwnedTable { ra } = *self {
            diag.faulting_ra = Some(ra);
            return;
        }
        let Some(interrupt) = self.interrupt() else {
            return;
        };
        diag.faulting_ea = interrupt.dar();
        diag.data_access = interrupt.store().map(|store| DataAccessFault {
            store,
            refused_by: None,
        });
        diag.interrupt = Some(interrupt.record(pc));
    }

    /// The PPE interrupt, or `None` for a CellGov stop.
    pub(crate) fn interrupt(&self) -> Option<&PpuInterrupt> {
        match self {
            Self::Interrupt(interrupt) => Some(interrupt),
            _ => None,
        }
    }

    /// The fault class.
    pub fn class(&self) -> PpuFaultClass {
        match self {
            Self::Interrupt(interrupt) => interrupt.class(),
            Self::UnimplementedInstruction { .. } => PpuFaultClass::Unimplemented,
            Self::DebugBreak => PpuFaultClass::DebugBreak,
            Self::Internal(_) => PpuFaultClass::Internal,
            Self::Checkstop => PpuFaultClass::Checkstop,
            Self::Unmodelled(_)
            | Self::UnmodelledStorage { .. }
            | Self::DeviceOwnedStorage { .. }
            | Self::DeviceOwnedTable { .. }
            | Self::RefusedRegister { .. }
            | Self::UnsourcedStorage { .. } => PpuFaultClass::Unmodelled,
        }
    }

    /// Returns the guest fault code published by the execution unit.
    pub fn guest_code(&self) -> u32 {
        match self {
            Self::Interrupt(interrupt) => interrupt.guest_code(),
            Self::UnimplementedInstruction { kind, .. } => {
                FAULT_UNIMPLEMENTED_INSN | u32::from(kind_index(*kind))
            }
            Self::DebugBreak => FAULT_DEBUG_BREAK,
            Self::Internal(_) => FAULT_INTERNAL,
            Self::Checkstop => FAULT_CHECKSTOP,
            Self::Unmodelled(_) => FAULT_UNMODELLED,
            Self::UnmodelledStorage { .. } => FAULT_UNMODELLED_STORAGE,
            Self::DeviceOwnedStorage { .. } => FAULT_DEVICE_OWNED_STORAGE,
            Self::DeviceOwnedTable { .. } => FAULT_DEVICE_OWNED_TABLE,
            Self::RefusedRegister { .. } => FAULT_REFUSED_REGISTER,
            Self::UnsourcedStorage { .. } => FAULT_UNSOURCED_STORAGE,
        }
    }
}

//! The PPE interrupts a PPU thread can take: their vector addresses, and
//! the SRR1 and DSISR bits that record their cause.
//!
//! The bit numbers are the ones the ISA prints: bit 0 is the most
//! significant bit of the 64-bit SRR1 and of the 32-bit DSISR.

/// The mask of ISA bit `bit` of a 64-bit register.
pub const fn doubleword_bit(bit: u32) -> u64 {
    1 << (63 - bit)
}

/// The mask of ISA bit `bit` of a 32-bit register.
pub const fn word_bit(bit: u32) -> u32 {
    1 << (31 - bit)
}

/// System reset interrupt vector of PPE hardware thread 1, where the
/// thread starts and resumes.
///
/// [CBE-Handbook p:246 s:9.5.1] The system reset interrupt vector for thread 1 is fixed at real address 0x100.
pub const VECTOR_SYSTEM_RESET_THREAD1: u64 = 0x100;

/// Machine check interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36 gives each interrupt vector's effective address.
pub const VECTOR_MACHINE_CHECK: u64 = 0x200;

/// Data storage interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_DATA_STORAGE: u64 = 0x300;

/// Data segment interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_DATA_SEGMENT: u64 = 0x380;

/// Instruction storage interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_INSTRUCTION_STORAGE: u64 = 0x400;

/// Instruction segment interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_INSTRUCTION_SEGMENT: u64 = 0x480;

/// External interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_EXTERNAL: u64 = 0x500;

/// Alignment interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_ALIGNMENT: u64 = 0x600;

/// Program interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_PROGRAM: u64 = 0x700;

/// Floating-point unavailable interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_FP_UNAVAILABLE: u64 = 0x800;

/// Decrementer interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_DECREMENTER: u64 = 0x900;

/// System call interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_SYSTEM_CALL: u64 = 0xC00;

/// Trace interrupt vector.
///
/// [PPC-Book3 p:65 s:5.5] Figure 36.
pub const VECTOR_TRACE: u64 = 0xD00;

/// VXU unavailable interrupt vector.
///
/// [CBE-Handbook p:258 s:9.5.15] The PPE's VXU unavailable interrupt is at 0xF20.
pub const VECTOR_VXU_UNAVAILABLE: u64 = 0xF20;

/// Hypervisor decrementer interrupt vector.
///
/// [CBE-Handbook p:245 s:9.5] Table 9-3 gives the effective address of each PPE interrupt vector.
pub const VECTOR_HYPERVISOR_DECREMENTER: u64 = 0x980;

/// System error interrupt vector, which only the PPE has.
///
/// [CBE-Handbook p:245 s:9.5] Table 9-3.
pub const VECTOR_SYSTEM_ERROR: u64 = 0x1200;

/// Maintenance interrupt vector, which only the PPE has.
///
/// [CBE-Handbook p:245 s:9.5] Table 9-3.
pub const VECTOR_MAINTENANCE: u64 = 0x1600;

/// Thermal management interrupt vector, which only the PPE has.
///
/// [CBE-Handbook p:261 s:9.5.18] The PPE's thermal management interrupt vector is at 0x1800.
pub const VECTOR_THERMAL_MANAGEMENT: u64 = 0x1800;

/// The real address of each interrupt vector where the PPE starts an
/// interrupt handler.
///
/// The list holds the system reset vector of thread 1 and each other
/// vector that the PPE implements. The kernel run starts thread 0 at the
/// ELF entry, so the list leaves out the selectable system reset vector
/// of thread 0.
///
/// [PPC-Book3 p:31 s:4.2.7] Real page 0 past its first 256 bytes holds the interrupt vectors, and the two real pages at 0x1000 are for implementation-specific use.
/// [CBE-Handbook p:245 s:9.5] Table 9-3 lists the PPE interrupt vectors, and each vector that it does not list is reserved.
/// [CBE-Handbook p:245 s:9.5] The PPE does not implement the performance monitor interrupt at 0xF00.
/// [CBE-Handbook p:246 s:9.5.1] HID1 selects the system reset vector of thread 0, and the vector of thread 1 is fixed at 0x100.
pub const PPE_INTERRUPT_VECTORS: [u64; 18] = [
    VECTOR_SYSTEM_RESET_THREAD1,
    VECTOR_MACHINE_CHECK,
    VECTOR_DATA_STORAGE,
    VECTOR_DATA_SEGMENT,
    VECTOR_INSTRUCTION_STORAGE,
    VECTOR_INSTRUCTION_SEGMENT,
    VECTOR_EXTERNAL,
    VECTOR_ALIGNMENT,
    VECTOR_PROGRAM,
    VECTOR_FP_UNAVAILABLE,
    VECTOR_DECREMENTER,
    VECTOR_HYPERVISOR_DECREMENTER,
    VECTOR_SYSTEM_CALL,
    VECTOR_TRACE,
    VECTOR_VXU_UNAVAILABLE,
    VECTOR_SYSTEM_ERROR,
    VECTOR_MAINTENANCE,
    VECTOR_THERMAL_MANAGEMENT,
];

/// SRR1 bits 33:36 and 42:47: the interrupt's own information. An
/// interrupt copies the remaining SRR1 bits from the MSR.
///
/// [PPC-Book3 p:62 s:5.4] An interrupt loads SRR1 bits 33:36 and 42:47 with information specific to its type, and bits 0:32, 37:41 and 48:63 with the MSR.
pub const SRR1_INTERRUPT_INFO: u64 = 0x0000_0000_783F_0000;

/// SRR1 bit 33: an instruction fetch found no translation.
///
/// [PPC-Book3 p:68 s:5.5.5] An instruction storage interrupt sets bit 33 when no translation is found, 35 for a no-execute or guarded fetch, and 36 for a protection refusal.
pub const SRR1_FETCH_NOT_FOUND: u64 = doubleword_bit(33);

/// SRR1 bit 35: a fetch from no-execute or guarded storage.
///
/// [PPC-Book3 p:68 s:5.5.5] See [`SRR1_FETCH_NOT_FOUND`].
pub const SRR1_FETCH_NO_EXECUTE: u64 = doubleword_bit(35);

/// SRR1 bit 36: storage protection refused a fetch.
///
/// [PPC-Book3 p:68 s:5.5.5] See [`SRR1_FETCH_NOT_FOUND`].
pub const SRR1_FETCH_PROTECTION: u64 = doubleword_bit(36);

/// SRR1 bit 43: a floating-point enabled program interrupt.
///
/// [PPC-Book3 p:72 s:5.5.9] A program interrupt sets bit 43 for floating-point enabled, 44 for illegal instruction, 45 for privileged instruction and 46 for trap, and clears bit 47 when SRR0 addresses the instruction that caused it.
pub const SRR1_PROGRAM_FP_ENABLED: u64 = doubleword_bit(43);

/// SRR1 bit 44: an illegal-instruction program interrupt.
///
/// [PPC-Book3 p:72 s:5.5.9] See [`SRR1_PROGRAM_FP_ENABLED`].
pub const SRR1_PROGRAM_ILLEGAL: u64 = doubleword_bit(44);

/// SRR1 bit 45: a privileged-instruction program interrupt.
///
/// [PPC-Book3 p:72 s:5.5.9] See [`SRR1_PROGRAM_FP_ENABLED`].
pub const SRR1_PROGRAM_PRIVILEGED: u64 = doubleword_bit(45);

/// SRR1 bit 46: a trap program interrupt.
///
/// [PPC-Book3 p:72 s:5.5.9] See [`SRR1_PROGRAM_FP_ENABLED`].
pub const SRR1_PROGRAM_TRAP: u64 = doubleword_bit(46);

/// SRR1 bit 43: the PPE sets it on every trace interrupt.
///
/// [CBE-Handbook p:257 s:9.5.14] Table 9-16: a trace interrupt sets SRR1 bit 43 and clears bits 33:36, 42 and 44:47.
pub const SRR1_TRACE: u64 = doubleword_bit(43);

/// SRR1 bit 33 of a direct external interrupt, as the PPE saves it in
/// HSRR1 and lv1's handler passes it on.
///
/// [CBE-Handbook p:277 s:9.8] Table 9-27: the PPE sets HSRR1 bit 33 on an external interrupt, and clears bit 42 on one that LPCR\[MER\] did not cause.
pub const SRR1_EXTERNAL: u64 = doubleword_bit(33);

/// SRR1 bits 33 and 42 of a mediated external interrupt, as the PPE
/// saves them in HSRR1.
///
/// lv1 runs the kernel with LPCR\[LPES\] = 0b01 and LPCR\[RMI\] = 1. The
/// first two citations below disagree on bit 42 for that value: the first
/// sets it, and the second needs RMI = 0. The console sets both bits.
///
/// [CBE-Handbook p:276 s:9.7] HSRR1 bit 42 is 1 for a mediated external interrupt when LPCR\[LPES\] bit 0 is 0.
/// [CBE-Handbook p:277 s:9.8] Table 9-27: HSRR1 bit 42 is 1 for an external interrupt that LPCR\[MER\] caused when RMI is 0, and HSRR1 bit 33 is 1 for every external interrupt.
/// [CBE-Handbook p:306 s:10.4.3] LPCR bits 60 and 61 are LPES, and LPCR bit 62 is RMI.
///
/// Facts: `lv1.interrupt.external_srr1.bits_33_and_42`,
/// `lv1.interrupt.interprocessor_interrupt_take.7`.
pub const SRR1_MEDIATED_EXTERNAL: u64 = SRR1_EXTERNAL | doubleword_bit(42);

/// DSISR bit 1: the access found no translation.
///
/// [PPC-Book3 p:67 s:5.5.3] A data storage interrupt sets DSISR bit 1 when no translation is found, bit 4 when storage protection refuses the access, and bit 6 for a store or `dcbz`.
pub const DSISR_NOT_FOUND: u32 = word_bit(1);

/// DSISR bit 4: storage protection refused the access.
///
/// [PPC-Book3 p:67 s:5.5.3] See [`DSISR_NOT_FOUND`].
pub const DSISR_PROTECTION: u32 = word_bit(4);

/// DSISR bit 6: the access was a store or `dcbz`.
///
/// [PPC-Book3 p:67 s:5.5.3] See [`DSISR_NOT_FOUND`].
pub const DSISR_STORE: u32 = word_bit(6);

/// DSISR bit 9: the access matched the data address breakpoint.
///
/// [PPC-Book3 p:67 s:5.5.3] A data storage interrupt sets DSISR bit 9 for a data address compare match or a data address breakpoint match.
pub const DSISR_BREAKPOINT: u32 = word_bit(9);

/// DSISR bit 10: the PPE sets it on every data segment interrupt.
///
/// [CBE-Handbook p:251 s:9.5.4] A data segment interrupt sets DSISR bit 6 on a store or `dcbz`, sets bit 10, and clears the others.
pub const DSISR_SEGMENT: u32 = word_bit(10);

#[cfg(test)]
#[path = "tests/ppu_interrupt_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ppu_interrupt_delivery_tests.rs"]
mod delivery_tests;

#[cfg(test)]
#[path = "tests/ppu_interrupt_trace_tests.rs"]
mod trace_tests;

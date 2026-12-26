//! The numbers of the logical SPE hypercalls, with the isolated SPE
//! calls of the SELF decryption path.

/// `construct_logical_spe`: seven inputs and six outputs.
///
/// The inputs:
/// - r3 to r7 are five page shifts.
/// - r8 is the vas id.
/// - r9 is the SPE type.
///
/// The outputs, from r4:
/// - the priv2 area's address;
/// - the problem state area's address;
/// - the local store's address;
/// - an unused value;
/// - the shadow page's address;
/// - the spe id.
///
/// Linux `arch/powerpc/platforms/ps3/spu.c`, `construct_spu`, makes the
/// call in this form. The lv1 handler [OFW-4.93 lv1 a:0x31AB6C] reads
/// the inputs and writes the outputs in this form; see
/// [`crate::lv1::spe`].
pub const CONSTRUCT_LOGICAL_SPE: u64 = 57;

/// `destruct_logical_spe`: one input and no output.
///
/// The input is the spe id in r3.
///
/// Linux `arch/powerpc/platforms/ps3/spu.c`, `destruct_spu`, makes the
/// call in this form. The lv1 handler [OFW-4.93 lv1 a:0x2FD878] reads r3
/// and writes no output; see [`crate::lv1::spe`].
pub const DESTRUCT_LOGICAL_SPE: u64 = 54;

/// `get_spe_irq_outlet`: two inputs and one output.
///
/// The inputs are the spe id in r3 and the interrupt class in r4. The
/// output in r4 is the id of the class's irq outlet.
///
/// Linux `arch/powerpc/platforms/ps3/interrupt.c`, `ps3_spe_irq_setup`,
/// makes the call in this form. The lv1 handler
/// [OFW-4.93 lv1 a:0x2FC968] reads the inputs and writes the output in
/// this form; see [`crate::lv1::spe`].
pub const GET_SPE_IRQ_OUTLET: u64 = 78;

/// `set_spe_transition_notifier`: three inputs and no output.
///
/// The inputs:
/// - r3 is the spe id.
/// - r4 is the mask.
/// - r5 is the id of the event receive port, or 0 for no port.
///
/// Linux `arch/powerpc/include/asm/lv1call.h` gives the call three inputs
/// and no output. The lv1 handler [OFW-4.93 lv1 a:0x2FCF68] reads the
/// inputs in this form; see [`crate::lv1::spe`].
pub const SET_SPE_TRANSITION_NOTIFIER: u64 = 64;

/// `logical_spu_set_run_timeout`: two inputs and no output.
///
/// The inputs are the spe id in r3 and the run time limit in time base
/// ticks in r4.
///
/// The OtherOS++ copy of `lv1call.h` gives the call two inputs and no
/// output, as `undocumented_function_138`. The lv1 handler
/// [OFW-4.93 lv1 a:0x31BD54] reads the inputs in this form; see
/// [`crate::lv1::spe`].
pub const LOGICAL_SPU_SET_RUN_TIMEOUT: u64 = 138;

/// `enable_logical_spe`: two inputs and no output.
///
/// The inputs are the spe id in r3 and a resource id in r4.
///
/// Linux `arch/powerpc/platforms/ps3/spu.c`, `enable_spu`, makes the call
/// in this form. The lv1 handler [OFW-4.93 lv1 a:0x2FD394] reads r3 and
/// gives r4 to its method [OFW-4.93 lv1 a:0x2FD3C0]
/// [OFW-4.93 lv1 a:0x2FD65C]; see [`crate::lv1::spe`].
pub const ENABLE_LOGICAL_SPE: u64 = 207;

/// `set_spe_interrupt_mask`: three inputs and no output.
///
/// The inputs:
/// - r3 is the spe id.
/// - r4 is the interrupt class.
/// - r5 is the interrupt mask of that class.
///
/// Linux `arch/powerpc/platforms/ps3/spu.c`, `int_mask_set`, makes the
/// call in this form. The lv1 handler [OFW-4.93 lv1 a:0x2FE570] reads the
/// inputs in this form; see [`crate::lv1::spe`].
pub const SET_SPE_INTERRUPT_MASK: u64 = 61;

/// `set_slb_for_logical_spu`: five inputs and no output.
///
/// The inputs:
/// - r3 is the spe id.
/// - r4 is the operation on the SPE's segment lookaside buffer (SLB).
/// - r5 is the index of the SLB entry.
/// - r6 is the ESID doubleword of a write, or the operand of an
///   invalidate.
/// - r7 is the VSID doubleword of a write.
///
/// The OtherOS++ copy of `lv1call.h` gives the call five inputs and no
/// output, as `undocumented_function_62`. The lv1 handler
/// [OFW-4.93 lv1 a:0x31AFC0] gives the five inputs to its worker
/// [OFW-4.93 lv1 a:0x31B060-0x31B074]; see [`crate::lv1::spe::slb`].
pub const SET_SLB_FOR_LOGICAL_SPU: u64 = 62;

/// `clear_spe_interrupt_status`: four inputs and no output.
///
/// The inputs:
/// - r3 is the spe id.
/// - r4 is the interrupt class.
/// - r5 is the mask of the status bits to clear.
/// - r6 is 0 in the kernel's call.
///
/// Linux `arch/powerpc/platforms/ps3/spu.c`, `int_stat_clear`, makes the
/// call in this form. The lv1 handler [OFW-4.93 lv1 a:0x2FE208] gives the
/// four inputs to its worker [OFW-4.93 lv1 a:0x2FE2B0] and writes no
/// output; see [`crate::lv1::spe`].
pub const CLEAR_SPE_INTERRUPT_STATUS: u64 = 66;

/// `get_spe_interrupt_status`: two inputs and one output.
///
/// The inputs are the spe id in r3 and the interrupt class in r4. The
/// output in r4 is the interrupt status of that class.
///
/// Linux `arch/powerpc/platforms/ps3/spu.c`, `int_stat_get`, makes the
/// call in this form. The lv1 handler [OFW-4.93 lv1 a:0x2FEBA4] reads the
/// inputs and writes the output in this form; see
/// [`crate::lv1::spe::interrupt_status`].
pub const GET_SPE_INTERRUPT_STATUS: u64 = 67;

/// `invalidate_spe_tlb`: one input and no output.
///
/// The input is the spe id in r3.
///
/// No public header lists the call. The kernel passes only r3
/// [OFW-4.93 lv2_kernel a:0x800000000003550C-0x8000000000035528], and the
/// lv1 handler [OFW-4.93 lv1 a:0x2FD980] reads no other input; see
/// [`crate::lv1::spe::tlb`].
pub const INVALIDATE_SPE_TLB: u64 = 89;

/// `authenticate_program_segment`: two inputs and no output.
///
/// The inputs:
/// - r3 is the spe id.
/// - r4 is the effective address of the parameter block of the request.
///
/// The OtherOS++ copy of `lv1call.h` gives the call two inputs and no
/// output, as `undocumented_function_99`. The name is psdevwiki's
/// [PS3DEVWIKI-HV-SYSCALLS s:HV_Syscalls]. The lv1 handler
/// [OFW-4.93 lv1 a:0x31C468] reads the inputs in this form
/// [OFW-4.93 lv1 a:0x31C478-0x31C504] and writes no output; see
/// [`crate::lv1::spe::authenticate`].
pub const AUTHENTICATE_PROGRAM_SEGMENT: u64 = 99;

/// `logical_spu_get_mfc_control`: two inputs and one output.
///
/// The inputs:
/// - r3 is the spe id.
/// - r4 is the offset of the register in the privilege 2 area.
///
/// The output in r4 is the register's value.
///
/// The OtherOS++ copy of `lv1call.h` gives the call two inputs and one
/// output, as `undocumented_function_167`. The lv1 handler
/// [OFW-4.93 lv1 a:0x31C80C] reads the inputs in this form
/// [OFW-4.93 lv1 a:0x31C894-0x31C8A0] and writes the output
/// [OFW-4.93 lv1 a:0x31C8A8-0x31C8B8]; see
/// [`crate::lv1::spe::mfc_control`].
pub const LOGICAL_SPU_GET_MFC_CONTROL: u64 = 167;

/// `disable_spe_execution_locked`: one input and no output.
///
/// The input is the spe id in r3.
///
/// No public header lists the call, and the name is psdevwiki's
/// [PS3DEVWIKI-HV-SYSCALLS s:HV_Syscalls]. The kernel passes only r3
/// [OFW-4.93 lv2_kernel a:0x800000000004EE88-0x800000000004EE98], and the
/// lv1 handler reads no other input
/// [OFW-4.93 lv1 a:0x31C0C0-0x31C144]; see
/// [`crate::lv1::spe::disable_execution`].
pub const DISABLE_SPE_EXECUTION_LOCKED: u64 = 137;

//! The interrupt mask update of a logical PPE thread:
//! - the handler of `did_update_interrupt_mask` (hypercall 31);
//! - its argument checks and the r3 of each;
//! - what lv1 does for the thread that the call names;
//! - the external interrupt that lv1's return raises, and the mediated
//!   external interrupt that lv1's handler takes.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! The handler reads two inputs:
//! - r3 is a logical PPE id;
//! - r4 is a hardware thread of that PPE, whose mask doublewords in its
//!   interrupt state bitmap changed; see [`super::interrupt`].
//!
//! The handler returns its status in r3, and r4 to r10 return 0.
//!
//! # The thread that the call names
//!
//! For the caller's own thread, the handler returns 0 and does nothing
//! else. For another thread, the handler runs the wake check on the lv1
//! context of that thread, sends the thread an interprocessor interrupt,
//! and returns 0.
//!
//! # The external interrupt
//!
//! On each hypercall's return, lv1 tests the caller's status shadow
//! against its mask. For a shared bit, lv1 raises the external
//! interrupt:
//! - With `MSR[EE]` set in the caller's saved MSR, lv1 gives SRR0 and
//!   SRR1 the saved pc and MSR. The return then enters
//!   [`EXTERNAL_INTERRUPT_VECTOR`] with [`external_interrupt_msr`].
//! - Otherwise, lv1 sets [`LPCR_MER`] in the LPCR.
//!
//! lv1 keeps no record of the raise. The next return to the thread tests
//! the shadow and the mask again. So a mask change raises the external
//! interrupt only for a bit that is set in the status shadow.
//!
//! # The mediated external interrupt
//!
//! With [`LPCR_MER`] set, the thread takes an external interrupt into
//! lv1 once its `MSR[EE]` is 1 outside hypervisor state. lv1's handler
//! clears [`LPCR_MER`] and tests the shadow against the mask again:
//! - For a shared bit, the handler enters the vector at +496 of the
//!   context with [`external_interrupt_msr`]. The guest's SRR0 and SRR1
//!   get the interrupted pc and MSR.
//! - For no shared bit, the handler returns to the interrupted address,
//!   and SRR0 and SRR1 keep their values.
//!
//! The handler enters no vector, and sets [`LPCR_MER`] again, in these
//! cases:
//! - the saved `MSR[EE]` is 0;
//! - the bytes at +1832 and +1833 of the context are both set. While
//!   the thread runs guest code, +1833 is clear; see the context bytes
//!   below;
//! - the saved pc is [`MEDIATED_UNDELIVERED_PC`].
//!
//! # The interprocessor interrupt
//!
//! lv1's raise sends an interprocessor interrupt to a running thread
//! other than the caller; see [`super::send_event`]. lv1 signals the
//! thread through the interrupt controller, and keeps no flag of it in
//! the thread's context. The thread takes the interrupt at its next
//! instruction boundary outside hypervisor state, whatever its
//! `MSR[EE]`, at lv1's vector 0x500.
//!
//! The vector branches to the handler of the mediated take. For this
//! interrupt, the handler does these steps:
//! 1. It drains the thread's interrupt pending port.
//! 2. It tests the decrementer.
//! 3. It clears [`LPCR_MER`].
//! 4. For a thread in hypervisor state with `MSR[PR]` = 0 and the byte
//!    at +1832 clear, it returns with no shadow test.
//! 5. It makes the shadow test, and enters the vector or sets
//!    [`LPCR_MER`], as for the mediated take.
//!
//! Before step 5, lv1's handler can switch the hardware thread to another
//! lv1 context. CellGov's hypervisor runs one context on each hardware
//! thread, so it models no switch.
//!
//! # The context bytes
//!
//! The handler reads the bytes at +1826, +1832 and +1833 of the thread's
//! lv1 context. lv1 runs parts of its own code with `MSR[EE]` set, in a
//! bracket of two functions. The bracket can set +1833 when it opens and
//! clears it when it closes, and it sets +1832 when it closes. No image
//! read shows a return to guest code inside an open bracket, and no
//! image read gives another store to +1833.
//!
//! While the thread runs guest code, the bytes hold these values:
//! - +1833 is clear. For a take with `MSR[EE]` set, lv1 then enters the
//!   vector whatever +1832 holds.
//! - +1832 is set once the thread closed a bracket. The entry test acts
//!   on it only for a thread in hypervisor state, and on the path of a
//!   negative decrementer. On that path, +1832 gives the interrupted
//!   context the saved pc [`MEDIATED_UNDELIVERED_PC`].
//! - +1826 is clear. +1826 asks the thread to switch to another lv1
//!   context, and CellGov's hypervisor makes no such request.
//!
//! Facts: `hcall:did_update_interrupt_mask`,
//! `topic:lv1.interrupt.test_of_the_shadow_against_the_mask`,
//! `topic:lv1.interrupt.return_s_external_interrupt_raise`,
//! `topic:lv1.interrupt.mediated_external_interrupt_take`,
//! `topic:lv1.interrupt.interprocessor_interrupt_take`, `topic:lv1.interrupt.context_bytes`,
//! `topic:lv1.interrupt.4_93_kernel_s_calls_of_did_update_interrupt_mask`,
//! `topic:lv1.dispatch.external_interrupt_raise`, `topic:lv1.dispatch.external_interrupt_handler`,
//! `topic:lv1.dispatch.interprocessor_interrupt`, `topic:lv1.dispatch.device_interrupt`.

/// The handler of hypercall 31 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterruptMaskHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `did_update_interrupt_mask` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 31 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const INTERRUPT_MASK_HANDLERS: &[InterruptMaskHandler] = &[InterruptMaskHandler {
    firmware: "4.93",
    handler: 0x2E9354,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn interrupt_mask_handler(firmware: &str) -> Option<&'static InterruptMaskHandler> {
    INTERRUPT_MASK_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The vector at which lv1's return gives a thread its external
/// interrupt: the value at +496 of the thread's lv1 context.
///
/// The context constructor stores this value at +496 of each context
/// [OFW-4.93 lv1 a:0x2C3DB8] [OFW-4.93 lv1 a:0x2C3DC8].
///
/// The threads of the GameOS partition keep this vector while the kernel
/// runs. One other store at +496 reaches only the contexts of the policy
/// module's partition, [`LPAR_ID_PME`](super::partition::LPAR_ID_PME).
///
/// Facts: `topic:lv1.interrupt.external_interrupt_vector`.
pub const EXTERNAL_INTERRUPT_VECTOR: u64 = 0x500;

/// The LPCR bit that lv1 sets for an external interrupt of a
/// thread whose saved `MSR[EE]` is 0: bit 52, MER.
///
/// [CBE-Handbook p:306 s:10.4.3] LPCR bit 52 is MER, the mediated external exception request, which each thread holds.
/// [CBE-Handbook p:275 s:9.7] For a direct external interrupt and a partition with MSR\[EE\] = 0, the hypervisor returns to the partition and sets LPCR\[MER\] to 1.
pub const LPCR_MER: u64 = 0x800;

/// The saved pc of a mediated external interrupt for which lv1 enters no
/// vector: 0x28B8, a trampoline slot of lv1.
///
/// lv1 compares the saved pc with the doubleword at r2 - 9856
/// [OFW-4.93 lv1 a:0x188C-0x18A8], which holds 0x28B8
/// [OFW-4.93 lv1 a:0x3579B8]. lv1 sends its own interrupted wait to
/// that slot [OFW-4.93 lv1 a:0x1840-0x1860].
pub const MEDIATED_UNDELIVERED_PC: u64 = 0x28B8;

/// The MSR bits 48 to 63, which lv1's raise clears in the saved MSR
/// [OFW-4.93 lv1 a:0x1904].
pub const EXTERNAL_INTERRUPT_MSR_CLEARED: u64 = 0xFFFF;

/// The MSR that lv1's raise gives a thread whose saved MSR is `msr`.
///
/// The raise clears bits 48 to 63 and sets bit 0, SF
/// [OFW-4.93 lv1 a:0x18FC-0x1910].
pub const fn external_interrupt_msr(msr: u64) -> u64 {
    (msr & !EXTERNAL_INTERRUPT_MSR_CLEARED) | crate::hw::ppu_supervisor::MSR_SF
}

/// The r3 of `did_update_interrupt_mask` for an r3 that names no live
/// logical PPE of the partition: `LV1_NO_ENTRY` (-6), with r3 marked in
/// the high word [OFW-4.93 lv1 a:0x2E9508-0x2E9514].
///
/// As with `allocate_memory`, bit 32 marks r3 and bit 33 marks r4. The handler
/// checks the arguments in this order, and the first failure is the
/// answer:
/// 1. the logical PPE id in r3: the object's class word at +48 must be
///    the class that the TOC slot at r2 - 6984 holds, and its state word
///    at +188 must be 1 [OFW-4.93 lv1 a:0x2E94F8-0x2E9504]
///    [OFW-4.93 lv1 a:0x2E95E0-0x2E95E8];
/// 2. the thread in r4, [`INTERRUPT_MASK_THREAD_R3`].
pub const INTERRUPT_MASK_PPE_ID_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `did_update_interrupt_mask` for an r4 that is not below
/// [`super::interrupt::THREADS_PER_LOGICAL_PPE`], unsigned: -6, with r4
/// marked [OFW-4.93 lv1 a:0x2E95EC-0x2E95F8] [OFW-4.93 lv1 a:0x2E962C-0x2E9638].
pub const INTERRUPT_MASK_THREAD_R3: u64 = 0x0000_0002_FFFF_FFFA;

#[cfg(test)]
#[path = "tests/interrupt_mask_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/interrupt_mask_external_tests.rs"]
mod external_tests;

#[cfg(test)]
#[path = "tests/interrupt_mask_ppe_id_source_tests.rs"]
mod ppe_id_source_tests;

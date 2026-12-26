//! Records the handler and refusal codes for hypercall 31 (`did_update_interrupt_mask`).
//! See [`INTERRUPT_MASK_PPE_ID_R3`] for the argument check order.
//! If the test of the status shadow against the interrupt mask returns a nonzero result, lv1 raises an external interrupt.
//! If saved `MSR[EE]` is set, lv1 uses [`EXTERNAL_INTERRUPT_VECTOR`] and [`external_interrupt_msr`].
//! Otherwise, lv1 requests mediated delivery through [`LPCR_MER`].
//! CellGov keeps one lv1 context per hardware thread.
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
/// [OFW-4.93 lv1 a:0x3579B8]. The slot is the decrementer vector of the
/// kernel in lv1's own partition, and lv1's handler sends a thread of that
/// kernel there [OFW-4.93 lv1 a:0x1840-0x1860].
///
/// Facts: `lv1.dispatch.own_kernel_context_byte.decrementer_slot`.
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

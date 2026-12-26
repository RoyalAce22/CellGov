//! Hypercall 67, `get_spe_interrupt_status`: the interrupt status of one
//! interrupt class of a logical SPE.

/// The handler of hypercall 67 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeInterruptStatusHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `get_spe_interrupt_status` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 67 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// The worker makes these checks in this order. The first failure is
/// the answer:
/// 1. A class in r4 above 2 gets `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
///    with r4 marked. The worker does not read r3 on this path.
/// 2. An r3 that names no SPE gets `LV1_NO_ENTRY` (-6), with r3 marked.
///
/// The worker then calls the status method through the lock helper of
/// hypercall 54. The method returns 0 on each path, and gives r4 one of
/// these values:
/// - 0, when the doubleword at +184 of the SPE does not hold
///   [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`];
/// - otherwise the status of the class, ANDed with the class's entry of
///   [`SPE_INTERRUPT_CLASS_MASKS`].
///
/// The status of the class depends on the SPE type:
/// - For type 0, it is the class's interrupt status register of the
///   physical SPU. lv1 also stores the register's value, before the AND, in
///   the SPE's shadow page.
/// - For type 1, it is the status that lv1 keeps in its interrupt object of
///   the class. lv1 reads no register of the SPU.
///
/// r4 of a failed call is a stack value that no source gives. r5 to r10
/// return 0.
///
/// [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]: super::CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT
/// [`SPE_INTERRUPT_CLASS_MASKS`]: super::SPE_INTERRUPT_CLASS_MASKS
///
/// Facts: `hcall:get_spe_interrupt_status`,
/// `lv1.spe.type_1_interrupts.status_call`.
pub const SPE_INTERRUPT_STATUS_HANDLERS: &[SpeInterruptStatusHandler] =
    &[SpeInterruptStatusHandler {
        firmware: "4.93",
        handler: 0x2FEBA4,
    }];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn spe_interrupt_status_handler(firmware: &str) -> Option<&'static SpeInterruptStatusHandler> {
    SPE_INTERRUPT_STATUS_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

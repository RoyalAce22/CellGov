//! Hypercall 137, `disable_spe_execution_locked`: the call that ends the
//! request of a started type 1 SPE.

/// The handler of hypercall 137 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisableSpeExecutionHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `disable_spe_execution_locked` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 137 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// The worker makes the checks of hypercall 138 in the same order: the
/// partition check, the flag test, the lookup of the id, and the SPE
/// type. An id that fails the lookup or the type check gets
/// [`DISABLE_SPE_EXECUTION_NO_ENTRY_R3`]. The call function returns the
/// same r3 for an SPE that holds [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`]. The
/// method then answers by the doubleword at +184 of the SPE:
/// - An SPE that holds [`LOGICAL_SPE_TYPE_1_FLAGS`] gets
///   [`DISABLE_SPE_EXECUTION_WRONG_STATE_R3`], with no change.
/// - An SPE that holds [`LOGICAL_SPE_TYPE_1_STARTED_FLAGS`] leaves its run
///   list and goes back to [`LOGICAL_SPE_TYPE_1_FLAGS`]. r3 is 0.
/// - For an SPE that holds [`LOGICAL_SPE_TYPE_1_RUNNING_FLAGS`], lv1 ends
///   the run, and the SPE goes back to [`LOGICAL_SPE_TYPE_1_FLAGS`]. The
///   word at [`SPE_COMPLETION_STATUS_OFFSET`] of its shadow page is the
///   `SPU_Status` of the physical SPU at the end. r3 is 0.
/// - An SPE that holds another value gets 0xFFFF8000, with no change.
///
/// r4 to r10 of the answer are 0 on each path.
///
/// [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`]: super::DESTRUCT_LOGICAL_SPE_BUSY_BIT
/// [`LOGICAL_SPE_TYPE_1_FLAGS`]: super::LOGICAL_SPE_TYPE_1_FLAGS
/// [`LOGICAL_SPE_TYPE_1_STARTED_FLAGS`]: super::LOGICAL_SPE_TYPE_1_STARTED_FLAGS
/// [`LOGICAL_SPE_TYPE_1_RUNNING_FLAGS`]: super::LOGICAL_SPE_TYPE_1_RUNNING_FLAGS
/// [`SPE_COMPLETION_STATUS_OFFSET`]: super::authenticate::SPE_COMPLETION_STATUS_OFFSET
///
/// Facts: `hcall:disable_spe_execution_locked`, `lv1.spe.run_timeout_of_a_type_1_spe.9`.
pub const DISABLE_SPE_EXECUTION_HANDLERS: &[DisableSpeExecutionHandler] =
    &[DisableSpeExecutionHandler {
        firmware: "4.93",
        handler: 0x31C0C0,
    }];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn disable_spe_execution_handler(
    firmware: &str,
) -> Option<&'static DisableSpeExecutionHandler> {
    DISABLE_SPE_EXECUTION_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `disable_spe_execution_locked` for an r3 that names no SPE or
/// an SPE of a type other than 1: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x31BFC4-0x31BFE0] [OFW-4.93 lv1 a:0x31C06C-0x31C07C].
pub const DISABLE_SPE_EXECUTION_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `disable_spe_execution_locked` for a type 1 SPE that is not
/// started: `LV1_WRONG_STATE` (-11), with r3 marked
/// [OFW-4.93 lv1 a:0x317004-0x317010] [OFW-4.93 lv1 a:0x317360-0x317388].
pub const DISABLE_SPE_EXECUTION_WRONG_STATE_R3: u64 = 0x0000_0001_FFFF_FFF5;

//! Hypercall 167, `logical_spu_get_mfc_control`: the call that reads one
//! of two privilege 2 registers of the physical SPU of a logical SPE.

/// The handler of hypercall 167 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpuGetMfcControlHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `logical_spu_get_mfc_control` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 167 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// The worker makes the partition check of hypercall 62, looks up r3, and
/// refuses a type 0 SPE. The method then reads the register at the offset
/// r4 of the privilege 2 area: `MFC_CNTL`, or the low word of
/// [`SPU_OUT_INTR_MBOX_OFFSET`]. The handler copies its stack slot to r4
/// on each path, and a failure does not write the slot. r5 to r10 of the
/// answer are 0.
///
/// Facts: `topic:lv1.spe.get_mfc_control`.
pub const SPU_GET_MFC_CONTROL_HANDLERS: &[SpuGetMfcControlHandler] = &[SpuGetMfcControlHandler {
    firmware: "4.93",
    handler: 0x31C80C,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn spu_get_mfc_control_handler(firmware: &str) -> Option<&'static SpuGetMfcControlHandler> {
    SPU_GET_MFC_CONTROL_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The offset of `SPU_Out_Intr_Mbox` in the privilege 2 area of an SPE
/// [CBEA p:295 s:A.3].
pub const SPU_OUT_INTR_MBOX_OFFSET: u64 = 0x4000;

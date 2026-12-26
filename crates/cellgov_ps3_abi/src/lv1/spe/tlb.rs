//! Hypercall 89, `invalidate_spe_tlb`: one invalidate of cached address
//! translations in an SPE's physical SPU, through the register of its
//! translation lookaside buffer (TLB).

/// The handler of hypercall 89 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeTlbHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `invalidate_spe_tlb` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 89 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// The handler returns [`INVALIDATE_SPE_TLB_NO_ENTRY_R3`] for an r3 that
/// names no SPE, and for an SPE of a type other than 0. Otherwise it calls
/// the method through the lock helper of hypercall 54. The method returns
/// [`INVALIDATE_SPE_TLB_WRONG_STATE_R3`] for an SPE with no physical SPU.
/// For another SPE, it writes one fixed value to the register
/// TLB_Invalidate_Entry of the SPU, and returns 0. r4 to r10 of the answer
/// are 0 on each path.
///
/// One write to that register invalidates one congruence class of the TLB
/// [CBE-Handbook p:113].
///
/// Five kernel functions make the call, and none reads the status. Each
/// one first waits until MFC_CNTL shows that the MFC command queue of the
/// SPE is suspended. One function saves a context, two restore one, and
/// two purge the queue after the call.
///
/// Facts: `hcall:invalidate_spe_tlb`.
pub const SPE_TLB_HANDLERS: &[SpeTlbHandler] = &[SpeTlbHandler {
    firmware: "4.93",
    handler: 0x2FD980,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn spe_tlb_handler(firmware: &str) -> Option<&'static SpeTlbHandler> {
    SPE_TLB_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `invalidate_spe_tlb` for an r3 that names no SPE or an SPE of
/// a type other than 0: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x2FDB2C-0x2FDB38] [OFW-4.93 lv1 a:0x2FDC1C-0x2FDC2C].
pub const INVALIDATE_SPE_TLB_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `invalidate_spe_tlb` for an SPE with no physical SPU:
/// `LV1_WRONG_STATE` (-11), with r3 marked
/// [OFW-4.93 lv1 a:0x2FA5A4-0x2FA5C8].
pub const INVALIDATE_SPE_TLB_WRONG_STATE_R3: u64 = 0x0000_0001_FFFF_FFF5;

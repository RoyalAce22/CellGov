//! Hypercall 62, `set_slb_for_logical_spu`: lv1's copy of the segment
//! lookaside buffer (SLB) of a logical SPE.

/// The handler of hypercall 62 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeSlbHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `set_slb_for_logical_spu` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 62 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
///
/// The worker makes these checks in this order. The first failure is
/// the answer:
/// 1. A partition whose repository node `sys.lv1.iso_enbl` lacks bit 0
///    gets the status of the gate. The node of the GameOS partition has
///    the bit.
/// 2. An operation in r4 above [`SPE_SLB_INVALIDATE_ENTRY`] gets
///    [`SET_SPE_SLB_OPERATION_R3`].
/// 3. An index in r5 at or above [`SPE_SLB_ENTRIES`] gets
///    [`SET_SPE_SLB_INDEX_R3`], for each operation.
/// 4. An r3 that names no SPE, or that names a type 0 SPE, gets
///    [`SET_SPE_SLB_NO_ENTRY_R3`].
///
/// The method then changes the SPE's copy and returns 0. When the SPE has
/// a physical SPU, the method also writes the SPU's SLB registers. A new
/// SPE has no physical SPU, and each entry of its copy is 0. lv1 writes
/// the copy to the SPU when it starts the SPE. r4 to r10 of the answer are
/// 0 on each path.
///
/// The kernel makes the call for its type 2 SPEs, and for another SPE only
/// when a word of its global state is at most 0xFF. Otherwise it writes
/// the SLB registers itself.
///
/// Facts: `hcall:set_slb_for_logical_spu`, `topic:lv1.repository.isolation_enable`.
pub const SPE_SLB_HANDLERS: &[SpeSlbHandler] = &[SpeSlbHandler {
    firmware: "4.93",
    handler: 0x31AFC0,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn spe_slb_handler(firmware: &str) -> Option<&'static SpeSlbHandler> {
    SPE_SLB_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The number of SLB entries that lv1 keeps for a logical SPE
/// [OFW-4.93 lv1 a:0x31AD98-0x31AD9C] [OFW-4.93 lv1 a:0x2FC274-0x2FC298].
pub const SPE_SLB_ENTRIES: u64 = 8;

/// The operation in r4 that gives the entry r5 the ESID doubleword r6 and
/// the VSID doubleword r7 [OFW-4.93 lv1 a:0x2FA120-0x2FA134].
pub const SPE_SLB_WRITE_ENTRY: u64 = 0;

/// The operation in r4 that gives the entry r5 two doublewords of 0
/// [OFW-4.93 lv1 a:0x2FA204-0x2FA210].
pub const SPE_SLB_CLEAR_ENTRY: u64 = 1;

/// The operation in r4 that clears each entry
/// [OFW-4.93 lv1 a:0x2FA214-0x2FA224].
pub const SPE_SLB_INVALIDATE_ALL: u64 = 2;

/// The operation in r4 that clears each entry that r6 names; see
/// [`spe_slb_entry_matches`].
pub const SPE_SLB_INVALIDATE_ENTRY: u64 = 3;

/// The ESID field of an ESID doubleword [CBEA p:196] and of an operand of
/// [`SPE_SLB_INVALIDATE_ENTRY`] [CBEA p:199].
const ESID_MASK: u64 = 0xFFFF_FFFF_F000_0000;

/// The class bit of a VSID doubleword [CBEA p:197].
const VSID_CLASS_BIT: u64 = 0x80;

/// The class bit of an operand of [`SPE_SLB_INVALIDATE_ENTRY`]
/// [CBEA p:199].
const OPERAND_CLASS_BIT: u64 = 0x0800_0000;

/// Whether [`SPE_SLB_INVALIDATE_ENTRY`] with r6 = `operand` clears an
/// entry with the doublewords `esid` and `vsid`: the ESIDs and the class
/// bits are equal. lv1 does not test the entry's valid bit
/// [OFW-4.93 lv1 a:0x2FA190-0x2FA1C8].
pub const fn spe_slb_entry_matches(esid: u64, vsid: u64, operand: u64) -> bool {
    (esid ^ operand) & ESID_MASK == 0
        && (vsid & VSID_CLASS_BIT != 0) == (operand & OPERAND_CLASS_BIT != 0)
}

/// The r3 of `set_slb_for_logical_spu` for an operation above
/// [`SPE_SLB_INVALIDATE_ENTRY`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with
/// r4 marked [OFW-4.93 lv1 a:0x31AD90-0x31AD94]
/// [OFW-4.93 lv1 a:0x31AF2C-0x31AF3C].
pub const SET_SPE_SLB_OPERATION_R3: u64 = 0x0000_0002_FFFF_FFEF;

/// The r3 of `set_slb_for_logical_spu` for an index at or above
/// [`SPE_SLB_ENTRIES`]: `LV1_UNSUPPORTED_PARAMETER_VALUE` (-15), with r5
/// marked [OFW-4.93 lv1 a:0x31AD98-0x31AD9C]
/// [OFW-4.93 lv1 a:0x31AF40-0x31AF50].
pub const SET_SPE_SLB_INDEX_R3: u64 = 0x0000_0004_FFFF_FFF1;

/// The r3 of `set_slb_for_logical_spu` for an r3 that names no SPE or a
/// type 0 SPE: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x31AEBC-0x31AEC8] [OFW-4.93 lv1 a:0x31AF78-0x31AF88].
pub const SET_SPE_SLB_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

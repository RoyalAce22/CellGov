//! The segment lookaside buffer (SLB) of an SPE's MFC: its registers in
//! the privilege 2 area, the bits of an entry, and the state in which lv1
//! gives the MFC to an enabled SPE.
//!
//! An entry has the format of a PPE entry, so [`super::ppu_supervisor`]
//! names its fields.
//!
//! Facts: `topic:hw.spu.area_slb`, `topic:hw.spu.area_enable`.

use super::ppu_supervisor::{PPE_SLB_VSID_FLAGS, SLB_ESID, SLB_VALID};

/// `SLB_Index`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:195 s:14.2.2]
pub const SLB_INDEX_OFFSET: u64 = 0x0_1108;

/// `SLB_ESID`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:196 s:14.2.3]
pub const SLB_ESID_OFFSET: u64 = 0x0_1110;

/// `SLB_VSID`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:197 s:14.2.4]
pub const SLB_VSID_OFFSET: u64 = 0x0_1118;

/// `SLB_Invalidate_Entry`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:199 s:14.2.5]
pub const SLB_INVALIDATE_ENTRY_OFFSET: u64 = 0x0_1120;

/// `SLB_Invalidate_All`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:200 s:14.2.6]
pub const SLB_INVALIDATE_ALL_OFFSET: u64 = 0x0_1128;

/// The number of entries in the SLB of an SPE.
///
/// [CBE-Handbook p:103 s:4.3.3] The SPE's memory management unit has an 8-entry SLB.
pub const MFC_SLB_ENTRIES: usize = 8;

/// The value of `SLB_Index` after lv1 resets or enables the SPU: the last
/// entry that its walk clears.
///
/// Facts: `hw.spu.area_reset.slb`, `hw.spu.area_reset.slb_caller`, `hw.spu.area_enable.slb_reset`.
pub const MFC_SLB_INDEX_RESET: u8 = MFC_SLB_ENTRIES as u8 - 1;

/// The bits of `SLB_ESID`: the ESID and V.
///
/// [CBEA p:196 s:14.2.3] Bits 0:35 are the ESID, bit 36 is V, and the other bits are reserved.
pub const MFC_SLB_ESID_BITS: u64 = SLB_ESID | SLB_VALID;

/// The bits of `SLB_VSID` that the MFC implements: VSID bits 15:51, Ks,
/// Kp, N, L, C and the low bit of LP.
///
/// [CBEA p:197 s:14.2.4] Bits 0:51 are the VSID, bits 52:56 are Ks, Kp, N, L and C, and bits 58:59 are LP.
/// [CBE-Handbook p:103 s:4.3.3] The MFC implements 37 bits of the VSID, and its array holds C and N.
/// [CBE-Handbook p:106 s:4.3.4.2] LP is one bit that selects between two large page sizes.
pub const MFC_SLB_VSID_BITS: u64 = PPE_SLB_VSID_FLAGS;

/// The class bit C of `SLB_Invalidate_Entry`.
///
/// [CBEA p:199 s:14.2.5] Bit 36 is the class.
pub const SLB_INVALIDATE_CLASS: u64 = 1 << (63 - 36);

/// The class bit C of `SLB_VSID`.
///
/// [CBEA p:197 s:14.2.4] Bit 56 is the class.
pub const SLB_VSID_CLASS: u64 = 1 << (63 - 56);

/// The word that lv1 gives `MFC_SR1` of the SPU of an enabled SPE.
///
/// Facts: `hw.spu.area_enable.state_register`, `hw.spu.area_enable.state_register_word`.
pub const MFC_SR1_ENABLED: u64 = 0x33;

/// `MFC_SR1` R: the MFC translates the effective address of a command.
///
/// [CBEA p:216 s:15.1] R is 1 while translation is on.
pub const MFC_SR1_R: u64 = 1 << (63 - 59);

/// `MFC_SR1` PR: the MFC accesses pages in problem state.
///
/// [CBEA p:216 s:15.1] With PR 0, the MFC has privileged-state access to pages.
pub const MFC_SR1_PR: u64 = 1 << (63 - 60);

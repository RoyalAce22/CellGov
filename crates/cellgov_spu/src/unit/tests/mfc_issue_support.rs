//! The MFC-command fixture that the SPU unit tests share.

use crate::test_asm::{il, wrch};
use crate::SpuExecutionUnit;
use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::spu::MFC_CMD;

/// The command opcode and the MFC parameter channels it reads.
pub(crate) struct MfcIssue {
    pub(crate) cmd: u32,
    pub(crate) lsa: u32,
    pub(crate) eal: u32,
    pub(crate) size: u32,
    pub(crate) tag: u32,
}

/// A unit whose local store starts with `il $10, cmd; wrch $ch21, $10`
/// and whose MFC channels hold the parameters of `issue`, with `MFC_EAH`
/// zero.
pub(crate) fn unit_issuing(unit: u64, issue: &MfcIssue) -> SpuExecutionUnit {
    let mut unit = SpuExecutionUnit::new(UnitId::new(unit));
    let s = unit.state_mut();
    s.channels.mfc_lsa = issue.lsa;
    s.channels.mfc_eah = 0;
    s.channels.mfc_eal = issue.eal;
    s.channels.mfc_size = issue.size;
    s.channels.mfc_tag_id = issue.tag;
    s.ls[0..4].copy_from_slice(&il(10, issue.cmd).to_be_bytes());
    s.ls[4..8].copy_from_slice(&wrch(MFC_CMD, 10).to_be_bytes());
    unit
}

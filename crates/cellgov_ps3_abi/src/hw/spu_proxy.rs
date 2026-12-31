//! The registers of an SPE's problem state area that queue an MFC proxy
//! command and give its status.
//!
//! The other problem state offsets are in [`super::spu`].
//!
//! Facts: `hw.spu.area_start.proxy_command`,
//! `hw.spu.area_start.command_status`, `hw.spu.area_start.tag_poll`.

/// `MFC_LSA`'s offset: the local store address of the next command.
///
/// [CBEA p:81 s:8.1.5] MFC_LSA is at offset x'03004' of the problem state area.
pub const MFC_LSA_OFFSET: u32 = 0x0_3004;

/// The offset of `MFC_EAH` and `MFC_EAL`, which one doubleword store can
/// write.
///
/// [CBEA p:82 s:8.1.6] MFC_EAH is at offset x'03008' of the problem state area.
/// [CBEA p:84 s:8.2] One 64-bit store or two 32-bit stores write the effective address.
pub const MFC_EA_OFFSET: u32 = 0x0_3008;

/// `MFC_EAL`'s offset: the low word of the effective address.
///
/// [CBEA p:84 s:8.1.7] MFC_EAL is at offset x'0300C' of the problem state area.
pub const MFC_EAL_OFFSET: u32 = 0x0_300C;

/// The offset of the doubleword that holds `MFC_Size`, `MFC_Tag`,
/// `MFC_ClassID` and `MFC_Cmd`, each in 16 bits.
///
/// [CBEA p:80 s:8.1.4] MFC_Size is the upper half of the word at offset x'03010', and one 32-bit store writes it with MFC_Tag.
pub const MFC_PROXY_COMMAND_OFFSET: u32 = 0x0_3010;

/// `MFC_CMDStatus`'s offset, which is also that of `MFC_ClassID` and
/// `MFC_Cmd`. A load of it queues the command.
///
/// [CBEA p:86 s:8.3.1] MFC_CMDStatus is at offset x'03014' of the problem state area.
/// [CBEA p:85 s:8.2] A read of MFC_CMDStatus queues the command with its parameters.
pub const MFC_CMD_STATUS_OFFSET: u32 = 0x0_3014;

/// The number of entries of the proxy command queue.
///
/// Facts: `hw.mfc.proxy_command_queue.depth`,
/// `hw.spu.dma_after_stop.proxy_queue`.
pub const MFC_PROXY_QUEUE_DEPTH: u32 = 8;

/// `MFC_QStatus`'s offset.
///
/// [CBEA p:87 s:8.3.2] MFC_QStatus is at offset x'03104' of the problem state area.
pub const MFC_QSTATUS_OFFSET: u32 = 0x0_3104;

/// `MFC_QStatus` E: the proxy command queue holds no command (bit 0).
///
/// [CBEA p:87 s:8.3.2] E is bit 0, and bits 16:31 count the free entries of the proxy command queue.
pub const MFC_QSTATUS_E: u32 = 1 << 31;

/// `Prxy_QueryType`'s offset.
///
/// [CBEA p:89 s:8.4.1] Prxy_QueryType is at offset x'03204' of the problem state area.
pub const PRXY_QUERY_TYPE_OFFSET: u32 = 0x0_3204;

/// `Prxy_QueryMask`'s offset.
///
/// [CBEA p:90 s:8.4.2] Prxy_QueryMask is at offset x'0321C' of the problem state area.
pub const PRXY_QUERY_MASK_OFFSET: u32 = 0x0_321C;

/// `Prxy_TagStatus`'s offset.
///
/// [CBEA p:91 s:8.4.3] Prxy_TagStatus is at offset x'0322C' of the problem state area.
pub const PRXY_TAG_STATUS_OFFSET: u32 = 0x0_322C;

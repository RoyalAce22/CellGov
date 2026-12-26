//! The registers of an SPE's privilege 2 area that CellGov answers, and
//! the bits that the kernel keeps of the registers it loads.
//!
//! The problem-state register offsets are in [`super::spu`].
//!
//! Facts: `topic:hw.spu.area_registers`.

/// `MFC_CNTL`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:228 s:15.10] MFC_CNTL is at offset x'03000' of the privilege 2 area.
pub const MFC_CNTL_OFFSET: u64 = 0x0_3000;

/// `SPU_Cfg`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:239 s:16.4] SPU_Cfg is at offset x'04078' of the privilege 2 area.
pub const SPU_CFG_OFFSET: u64 = 0x0_4078;

/// `MFC_CNTL` Sc: a request to suspend both command queues (bit 63).
///
/// [CBEA p:229 s:15.10] Sc 0 requests normal queue operation, and 1 requests a suspend.
pub const MFC_CNTL_SC: u64 = 1;

/// `MFC_CNTL` Sm: a store with this bit set changes no Sc (bit 59).
///
/// [CBEA p:227 s:15.10] A store with Sm set leaves Sc as it was.
pub const MFC_CNTL_SM: u64 = 1 << (63 - 59);

/// `MFC_CNTL` Ss: both command queues are suspended (bits 54:55).
///
/// [CBEA p:229 s:15.10] Ss 00 is normal operation, and 11 is suspended.
pub const MFC_CNTL_SS: u64 = 0b11 << (63 - 55);

/// `MFC_CNTL` Q: both command queues are empty (bit 49).
///
/// [CBEA p:229 s:15.10] Q is 1 while the SPU queue and the proxy queue are both empty.
pub const MFC_CNTL_Q: u64 = 1 << (63 - 49);

/// `MFC_CNTL` Pc: a request to purge both command queues (bit 48).
///
/// [CBEA p:229 s:15.10] Pc 1 requests a purge.
pub const MFC_CNTL_PC: u64 = 1 << (63 - 48);

/// `MFC_CNTL` Ps: the purge of both command queues is complete (bits
/// 38:39).
///
/// [CBEA p:228 s:15.10] Ps 11 is a complete purge.
pub const MFC_CNTL_PS: u64 = 0b11 << (63 - 39);

/// `MFC_CNTL` R: a request to restart the command that a translation
/// fault stopped (bit 31).
///
/// [CBEA p:228 s:15.10] A store with R set reissues the command that waits on a translation fault.
pub const MFC_CNTL_R: u64 = 1 << (63 - 31);

/// `MFC_CNTL` Dh: a halt of the SPU decrementer (bit 28).
///
/// [CBEA p:228 s:15.10] Dh 1 halts the decrementer.
pub const MFC_CNTL_DH: u64 = 1 << (63 - 28);

/// The bits of `SPU_Cfg` that a load gives: its low word. The capture
/// `spu_raw_lifecycle` reads that word back as the two mode bits alone.
pub const SPU_CFG_READ_BITS: u64 = 0xFFFF_FFFF;

/// A kernel instruction that loads a register of an SPE's area and keeps
/// only some of its bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpuAreaReader {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The effective address of the load.
    pub reader: u64,
    /// The bits of the loaded register that the code after the load
    /// keeps.
    pub kept: u64,
}

/// One reader of the 4.93 kernel.
const fn reader(low: u64, kept: u64) -> SpuAreaReader {
    SpuAreaReader {
        firmware: "4.93",
        reader: 0x8000_0000_0000_0000 | low,
        kept,
    }
}

/// The loads of `SPU_Status`, `MFC_CNTL` and `SPU_Cfg` whose kept bits are
/// read, ascending by address.
///
/// They are the loads of six kernel functions, which the row comments
/// describe. Other kernel functions load these registers too. CellGov takes
/// a load that the table does not name as one that keeps every bit.
///
/// Facts: `topic:hw.spu.area_readers`.
pub const SPU_AREA_READERS: &[SpuAreaReader] = &[
    // The function that suspends and purges the MFC queues.
    // [OFW-4.93 lv2_kernel a:0x800000000003660C-0x8000000000036614]
    reader(0x3_660C, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000036640-0x8000000000036648]
    reader(0x3_6640, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x800000000003667C-0x8000000000036688]
    reader(0x3_667C, MFC_CNTL_PS),
    // [OFW-4.93 lv2_kernel a:0x800000000003669C-0x80000000000366A4]
    reader(0x3_669C, MFC_CNTL_SS),
    // The function that stops the SPU.
    // [OFW-4.93 lv2_kernel a:0x8000000000036728-0x8000000000036730]
    reader(0x3_6728, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000036744-0x800000000003674C]
    reader(0x3_6744, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000036780-0x8000000000036788]
    reader(0x3_6780, SPU_STATUS_RUNNING),
    // The function that initializes the SPU.
    // [OFW-4.93 lv2_kernel a:0x8000000000036BD0-0x8000000000036BD8]
    reader(0x3_6BD0, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000036BEC-0x8000000000036BF4]
    reader(0x3_6BEC, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000036C28-0x8000000000036C30]
    reader(0x3_6C28, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000036C38-0x8000000000036C44]
    reader(0x3_6C38, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000036C70-0x8000000000036C78]
    reader(0x3_6C70, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000036CAC-0x8000000000036CB8]
    reader(0x3_6CAC, MFC_CNTL_PS),
    // [OFW-4.93 lv2_kernel a:0x8000000000036CCC-0x8000000000036CD4]
    reader(0x3_6CCC, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000036F1C-0x8000000000036F24]
    reader(0x3_6F1C, SPU_STATUS_RUNNING),
    // The function that gives the configuration of a Raw SPU.
    // [OFW-4.93 lv2_kernel a:0x8000000000037204-0x800000000003720C]
    reader(0x3_7204, SPU_CFG_READ_BITS),
    // The function that suspends the MFC queues alone.
    // [OFW-4.93 lv2_kernel a:0x80000000000378FC-0x8000000000037904]
    reader(0x3_78FC, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000037930-0x8000000000037938]
    reader(0x3_7930, MFC_CNTL_SS),
    // The function that starts the SPU.
    // [OFW-4.93 lv2_kernel a:0x8000000000043CEC-0x8000000000043CF4]
    reader(0x4_3CEC, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000043D08-0x8000000000043D10]
    reader(0x4_3D08, MFC_CNTL_SS),
];

/// `SPU_Status` R as a bit of a loaded register.
const SPU_STATUS_RUNNING: u64 = super::spu::SPU_STATUS_R as u64;

/// The bits that the load at `pc` of the kernel of `firmware` keeps of a
/// register of an SPE's area. A load with no row keeps every bit.
pub fn kept_bits(firmware: &str, pc: u64) -> u64 {
    SPU_AREA_READERS
        .iter()
        .find(|row| row.firmware == firmware && row.reader == pc)
        .map_or(u64::MAX, |row| row.kept)
}

#[cfg(test)]
#[path = "tests/spu_area_tests.rs"]
mod tests;

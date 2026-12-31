//! The privilege 1 area of an SPE: where the chip puts it, and the
//! registers of it that CellGov answers.
//!
//! The interrupt status bits that a Raw SPU gives a process are in
//! [`crate::lv2::spu::raw_spu`].
//!
//! Facts: `topic:hw.spu.privilege_1`.

/// The offset of the privilege 1 area of the chip's SPE 0 from the base of
/// the chip's MMIO.
///
/// [CBE-Handbook p:123 s:5.1.2] The area of SPE 0 starts at x'40 0000'.
const FIRST_AREA: u64 = 0x40_0000;

/// The size of one SPE's privilege 1 area in bytes.
///
/// [CBE-Handbook p:123 s:5.1.2]
pub const SPU_PRIVILEGE_1_SIZE: u64 = 0x2000;

/// The real address of the privilege 1 area of the chip's SPE `chip_spe`,
/// on a chip whose MMIO starts at `mmio_base`.
///
/// `chip_spe` is the number that `BootSpes::chip_spe` gives for a physical
/// SPU index.
pub const fn spu_privilege_1_area(mmio_base: u64, chip_spe: u64) -> u64 {
    mmio_base + FIRST_AREA + chip_spe * SPU_PRIVILEGE_1_SIZE
}

/// The offset of the interrupt status register of each class, 0 to 2, in
/// the privilege 1 area. Each register is a doubleword.
///
/// [CBEA p:292 s:A.2]
pub const INT_STAT_OFFSETS: [u64; 3] = [0x140, 0x148, 0x150];

/// The class 0 status bits C and A, the MFC's DMA command error and DMA
/// alignment interrupts.
///
/// [CBEA p:274 s:21.7.1] Bit 62 is C, and bit 63 is A.
pub const INT_STAT_MFC_ERROR: u64 = 0x3;

/// The class 2 status bit H, set when the SPU stops at a halt instruction.
///
/// [CBEA p:276 s:21.7.3] Bit 61, H, is the SPU halt instruction trap status.
pub const INT_STAT_HALT: u64 = 0x4;

/// The interrupt class of the MFC's address translation, as an index into
/// [`INT_STAT_OFFSETS`].
///
/// [CBEA p:275 s:21.7.2] class 1 holds the MFC translation and address-compare interrupts.
pub const INT_CLASS_TRANSLATION: usize = 1;

/// The class 1 status bit MF, the MFC data storage interrupt.
///
/// [CBEA p:275 s:21.7.2] Bit 62, MF, is the status of the MFC data storage interrupt.
pub const INT_STAT_MFC_DATA_STORAGE: u64 = 0x2;

/// `MFC_DSISR`'s offset in the privilege 1 area.
///
/// [CBEA p:220 s:15.5] The register holds the cause of an MFC data storage interrupt.
pub const MFC_DSISR_OFFSET: u64 = 0x610;

/// `MFC_DAR`'s offset in the privilege 1 area.
///
/// [CBEA p:293 s:A.2] The MFC Data Address Register is at x'0620'.
pub const MFC_DAR_OFFSET: u64 = 0x620;

//! The privilege class of each PPE SPR number for `mfspr` and `mtspr`.
//!
//! The rows are the SPRs that the documents define for the PPE. A
//! direction that the figures omit for a defined number takes its class
//! from spr0:
//!
//! - spr0 = 1: privileged.
//! - spr0 = 0: reserved.
//!
//! These rows depart from that rule or from the figures:
//!
//! - The PIR write is in the hypervisor class, although the mtspr figure
//!   omits it.
//! - HID1 is SPR 1009, in the hypervisor class.
//!
//! Every other SPR number is reserved. A problem-state access to a
//! reserved number takes an illegal-instruction interrupt, as the PPE
//! handbook gives, also for spr0 = 1. The other PPE implementation
//! registers, EAR and SPRs 768-799 are reserved in the table. The
//! documents give no number for those implementation registers, and the
//! PPE can answer privileged for some of their numbers.
//!
//! Facts: `docs/reference/facts/hw/ppu.md`, section `PPU_SPR_MAP`.

/// The processor states in which the PPE runs an `mfspr` or `mtspr` of an SPR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SprClass {
    /// Every state runs the access.
    User,
    /// In problem state the PPE takes a privileged-instruction interrupt.
    Privileged,
    /// In problem state and in supervisor state the PPE takes a
    /// privileged-instruction interrupt.
    Hypervisor,
    /// In problem state the PPE takes an illegal-instruction interrupt.
    Reserved,
}

impl SprClass {
    /// Whether the PPE takes a privileged-instruction interrupt for the
    /// access in problem state.
    pub const fn privileged_in_problem_state(self) -> bool {
        matches!(self, Self::Privileged | Self::Hypervisor)
    }
}

/// One SPR the documents define, with its class for each direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SprRow {
    /// The SPR number, with its two 5-bit halves in reading order.
    pub spr: u16,
    /// The register's name.
    pub name: &'static str,
    /// The class of `mfspr` of this number.
    pub read: SprClass,
    /// The class of `mtspr` of this number.
    pub write: SprClass,
}

const fn row(spr: u16, name: &'static str, read: SprClass, write: SprClass) -> SprRow {
    SprRow {
        spr,
        name,
        read,
        write,
    }
}

use SprClass::{Hypervisor as H, Privileged as P, Reserved as R, User as U};

/// The SPRs the documents define for the PPE, sorted by number.
pub const PPU_SPR_MAP: &[SprRow] = &[
    row(1, "XER", U, U),
    row(8, "LR", U, U),
    row(9, "CTR", U, U),
    row(18, "DSISR", P, P),
    row(19, "DAR", P, P),
    row(22, "DEC", P, P),
    row(25, "SDR1", P, H),
    row(26, "SRR0", P, P),
    row(27, "SRR1", P, P),
    row(29, "ACCR", P, P),
    row(136, "CTRL", U, R),
    row(152, "CTRL", P, P),
    row(256, "VRSAVE", U, U),
    row(259, "SPRG3", U, R),
    row(268, "TB", U, R),
    row(269, "TBU", U, R),
    row(272, "SPRG0", P, P),
    row(273, "SPRG1", P, P),
    row(274, "SPRG2", P, P),
    row(275, "SPRG3", P, P),
    row(284, "TBL", P, H),
    row(285, "TBU", P, H),
    row(287, "PVR", P, P),
    row(304, "HSPRG0", H, H),
    row(305, "HSPRG1", H, H),
    row(309, "PURR", P, H),
    row(310, "HDEC", P, H),
    row(312, "RMOR", H, H),
    row(313, "HRMOR", H, H),
    row(314, "HSRR0", H, H),
    row(315, "HSRR1", H, H),
    row(318, "LPCR", H, H),
    row(319, "LPIDR", H, H),
    row(946, "PPE_TLB_Index_Hint", H, H),
    row(947, "PPE_TLB_Index", H, H),
    row(948, "PPE_TLB_RPN", H, H),
    row(949, "PPE_TLB_VPN", H, H),
    row(950, "PPE_TLB_RMT_Index", P, P),
    row(951, "PPE_TLB_RMT_Data", P, P),
    row(952, "DRSR0", P, P),
    row(953, "DRMR0", P, P),
    row(954, "DCIDR0", P, P),
    row(955, "DRSR1", P, P),
    row(956, "DRMR1", P, P),
    row(957, "DCIDR1", P, P),
    row(976, "IRSR0", P, P),
    row(977, "IRMR0", P, P),
    row(978, "ICIDR0", P, P),
    row(979, "IRSR1", P, P),
    row(980, "IRMR1", P, P),
    row(981, "ICIDR1", P, P),
    row(1009, "HID1", H, H),
    row(1013, "DABR", P, H),
    row(1015, "DABRX", P, H),
    row(1022, "BP_VR", P, P),
    // [PPC-Book3 p:17 s:3.3.6] Read access to the PIR is privileged.
    // [PPC-Book3 p:7 s:1.7.5] The PIR is a hypervisor resource, which only hypervisor state can modify.
    // [CBE-Handbook p:341 s:11.2.4.6] After power-on reset the PIR is read-only.
    row(1023, "PIR", P, H),
];

/// The row for SPR `spr`, or `None` for a reserved number.
pub const fn spr_row(spr: u16) -> Option<&'static SprRow> {
    let mut i = 0;
    while i < PPU_SPR_MAP.len() {
        if PPU_SPR_MAP[i].spr == spr {
            return Some(&PPU_SPR_MAP[i]);
        }
        i += 1;
    }
    None
}

/// The class of an `mfspr` of SPR `spr`.
pub const fn spr_read_class(spr: u16) -> SprClass {
    match spr_row(spr) {
        Some(row) => row.read,
        None => SprClass::Reserved,
    }
}

/// The class of an `mtspr` of SPR `spr`.
pub const fn spr_write_class(spr: u16) -> SprClass {
    match spr_row(spr) {
        Some(row) => row.write,
        None => SprClass::Reserved,
    }
}

/// CTRL CT for a read on hardware thread 0: bits 0:1 = 0b10.
///
/// [CBE-Handbook p:307 s:10.4.4] CTRL bits 0:1 (CT) name the reading thread, 8:9 (TE) enable the threads, 31 is RUN.
pub const CTRL_CT_THREAD0: u32 = 0x8000_0000;

/// CTRL CT for a read on hardware thread 1: bits 0:1 = 0b01.
///
/// [CBE-Handbook p:307 s:10.4.4] See [`CTRL_CT_THREAD0`].
pub const CTRL_CT_THREAD1: u32 = 0x4000_0000;

/// CTRL TE bit 8: hardware thread 0 is enabled.
///
/// [CBE-Handbook p:307 s:10.4.4] See [`CTRL_CT_THREAD0`].
pub const CTRL_TE_THREAD0: u32 = 0x0080_0000;

/// CTRL TE bit 9: hardware thread 1 is enabled.
///
/// [CBE-Handbook p:307 s:10.4.4] See [`CTRL_CT_THREAD0`].
pub const CTRL_TE_THREAD1: u32 = 0x0040_0000;

/// The CTRL value a PS3 process's only running thread reads: thread 1
/// reads it, and only thread 1 is enabled.
///
/// The reference console reads it from `main()` in both runs of the
/// probe `ppu_may_trap_mfspr136`.
///
/// Facts: `docs/reference/facts/hw/ppu.md`, section `PS3_PROCESS_CTRL`.
pub const PS3_PROCESS_CTRL: u32 = CTRL_CT_THREAD1 | CTRL_TE_THREAD1;

/// The XER bits an `mtxer` keeps: SO, OV and CA (bits 32:34) and the
/// byte count (bits 57:63).
///
/// [PPC-Book1 p:32 s:3.2.2] XER bits 0:31 and 35:56 are reserved.
///
/// [PPC-Book1 p:3 s:1.5.2] A reserved bit written with 1 reads back as 0 or 1, by implementation.
///
/// The reference console reads the reserved bits back as 0 after an
/// `mtxer` of all ones (probe `ppu_reference_vectors`).
pub const XER_IMPLEMENTED_BITS: u64 = !super::ppu_status::XER_RESERVED;

/// The SPRG3 value a problem-state PS3 process reads.
///
/// [PPC-Book3 p:16 s:3.3.3] Problem-state software may read SPRG3; its content is the operating system's.
///
/// The reference console reads 0 in both runs of the probe
/// `ppu_may_trap_mfspr259`.
pub const PS3_PROCESS_SPRG3: u64 = 0;

#[cfg(test)]
#[path = "tests/ppu_spr_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ppu_spr_hypervisor_tests.rs"]
mod hypervisor_tests;

#[cfg(test)]
#[path = "tests/ppu_spr_pir_tests.rs"]
mod pir_tests;

#[cfg(test)]
#[path = "tests/ppu_spr_hid1_tests.rs"]
mod hid1_tests;

//! The data address breakpoint registers of one PPE hardware thread.

use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_HV, MSR_PR};
use cellgov_ps3_abi::lv1::dabr::{
    DABRX_BTI, DABRX_HYP, DABRX_PNH, DABRX_PRO, DABR_BT, DABR_DAB, DABR_DR, DABR_DW,
};

/// The DABR and the DABRX. CellGov's hypervisor sets them.
///
/// The default, with both registers 0, stands for a thread whose
/// registers the hypervisor never set. lv1 accepts no DABRX of 0.
///
/// Facts: `lv1.partition.set_dabr.3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DataBreakpoint {
    /// The data address breakpoint register.
    pub dabr: u64,
    /// The data address breakpoint register extension.
    pub dabrx: u64,
}

impl DataBreakpoint {
    /// Whether the hypervisor set the registers.
    pub(crate) fn is_set(self) -> bool {
        self.dabrx != 0
    }

    /// Whether some load or store can match with MSR `msr`.
    ///
    /// [PPC-Book3 p:40 s:4.7] A match needs MSR\[DR\] equal to DABR\[BT\] or DABRX\[BTI\] = 1, and the DABRX bit of the processor's privilege state.
    /// [PPC-Book3 p:40 s:4.7] The mechanism does not apply to a data access in real addressing mode.
    #[inline]
    pub(crate) fn armed(self, msr: u64) -> bool {
        if self.dabr & (DABR_DW | DABR_DR) == 0 || msr & MSR_DR == 0 {
            return false;
        }
        let privilege = if msr & MSR_PR != 0 {
            DABRX_PRO
        } else if msr & MSR_HV != 0 {
            DABRX_HYP
        } else {
            DABRX_PNH
        };
        self.dabrx & privilege != 0 && (self.dabr & DABR_BT != 0 || self.dabrx & DABRX_BTI != 0)
    }

    /// Whether a store (`store` true) or a load can match.
    ///
    /// [PPC-Book3 p:40 s:4.7] A store needs DABR\[DW\] = 1, and a load needs DABR\[DR\] = 1.
    pub(crate) fn watches(self, store: bool) -> bool {
        self.dabr & if store { DABR_DW } else { DABR_DR } != 0
    }

    /// The address of the doubleword that the breakpoint watches.
    pub(crate) fn doubleword(self) -> u64 {
        self.dabr & DABR_DAB
    }
}

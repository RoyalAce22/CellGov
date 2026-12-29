//! The fault registers of a physical SPU that lv1 copies to an SPE's shadow
//! page together with an interrupt status.

/// One fault register that lv1 copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaultCopy {
    /// The interrupt class of the status.
    pub class: usize,
    /// The status bits of which one must be set, or `None` when lv1 copies
    /// the register for each status of the class.
    pub status_bits: Option<u64>,
    /// The offset of the register in the privilege 1 area, and of its copy in
    /// the shadow page. Each is a doubleword.
    pub offset: u64,
    /// The copy, for the text of a stop.
    pub what: &'static str,
}

impl FaultCopy {
    /// Whether lv1 makes the copy for `status` of `class`.
    pub fn made_for(&self, class: usize, status: u64) -> bool {
        self.class == class && self.status_bits.is_none_or(|bits| status & bits != 0)
    }
}

/// The copies, in the order in which lv1 makes them. The copy of the status
/// follows them.
///
/// Facts: `lv1.spe.get_spe_interrupt_status_type_0_class_0_copy`,
/// `lv1.spe.get_spe_interrupt_status_type_0_class_1_dsisr_copy`,
/// `lv1.spe.get_spe_interrupt_status_type_0_class_1_address_copy`,
/// `lv1.spe.get_spe_interrupt_status_type_0_class_1_compare_copy`.
pub const FAULT_COPIES: [FaultCopy; 5] = [
    FaultCopy {
        class: 0,
        status_bits: Some(0x3),
        offset: 0xC00,
        what: "a copy of MFC_CER",
    },
    FaultCopy {
        class: 1,
        status_bits: Some(0x2),
        offset: 0x610,
        what: "a copy of MFC_DSISR",
    },
    FaultCopy {
        class: 1,
        status_bits: None,
        offset: 0x800,
        what: "a copy of MFC_DSIPR",
    },
    FaultCopy {
        class: 1,
        status_bits: None,
        offset: 0x620,
        what: "a copy of MFC_DAR",
    },
    FaultCopy {
        class: 1,
        status_bits: Some(0xC),
        offset: 0x810,
        what: "a copy of MFC_LSCRR",
    },
];

//! Register results for lv1's `sc` returns, including r0, r11, r12, CR, LR and CTR.
//!
//! Calls past the hypercall table take the `rfid` path. Calls in the table take the `hrfid` path.
//! Both preserve the SRR0 and SRR1 that `sc` saved unless the return delivers an external interrupt.
//! The `lv1_sc_return_registers` capture shows both returns from a problem-state caller.
//! [`table`] gives the `hrfid` results for a return that writes no DEC = 0.
//! [`decrementer_cr0`] gives the CR0 of a return that writes it.
//! See [`external_raise`] for delivery and [`delivering_table`] for the register results.
//!
//! Facts: `topic:lv1.dispatch.rfid_return`, `topic:lv1.dispatch.hrfid_return`,
//! `topic:lv1.dispatch.external_interrupt_raise`.

use cellgov_ps3_abi::hw::ppu_interrupt::SRR1_INTERRUPT_INFO;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_EE, MSR_INTERRUPT_CLEARED};
use cellgov_ps3_abi::lv1::dispatch::{
    CALLER_TSRL, HRFID_EARLY_LR, HRFID_EARLY_LR_FIRMWARE, HRFID_KEEPS_CR7_FIRMWARE, HRFID_LR,
};
use cellgov_ps3_abi::lv1::interrupt::THREADS_PER_LOGICAL_PPE;
use cellgov_ps3_abi::lv1::interrupt_mask::{
    external_interrupt_msr, EXTERNAL_INTERRUPT_MSR_CLEARED, EXTERNAL_INTERRUPT_VECTOR,
};
use cellgov_ps3_abi::lv1::table::HYPERCALL_TABLE_ENTRIES;

use crate::answer::{ThreadResume, UnmodelledError};

/// The MSR that the `sc` of each PPE hardware thread saved, by thread, or
/// `None` for a thread whose unit gives none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SavedMsrs(pub [Option<u64>; THREADS_PER_LOGICAL_PPE as usize]);

impl SavedMsrs {
    /// The saved MSR of the thread `thread`, or `None`.
    pub fn of(&self, thread: u8) -> Option<u64> {
        self.0.get(usize::from(thread)).copied().flatten()
    }
}

/// The external interrupt that lv1's return raises for a thread: the
/// return enters the vector with the new MSR.
///
/// The thread's SRR0 is the address after its `sc`, and its SRR1 is its
/// saved MSR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalDelivery {
    /// The vector, [`EXTERNAL_INTERRUPT_VECTOR`].
    pub vector: u64,
    /// The MSR at the vector, [`external_interrupt_msr`] of the saved MSR.
    pub msr: u64,
}

/// What lv1's raise does for a thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalRaise {
    /// The return enters the vector.
    Deliver(ExternalDelivery),
    /// The return sets LPCR\[MER\] [OFW-4.93 lv1 a:0x191C-0x1928]. The
    /// thread takes a mediated external interrupt when it sets `MSR[EE]`;
    /// see [`cellgov_ps3_abi::lv1::interrupt_mask`].
    Mediated,
}

impl ExternalRaise {
    /// The delivery, or `None` for [`Self::Mediated`].
    pub fn delivery(self) -> Option<ExternalDelivery> {
        match self {
            Self::Deliver(delivery) => Some(delivery),
            Self::Mediated => None,
        }
    }
}

/// What lv1's raise does for a thread whose `sc` saved the MSR `msr`.
///
/// With `MSR[EE]` = 0 the raise is [`ExternalRaise::Mediated`]
/// [OFW-4.93 lv1 a:0x18E0-0x18EC].
///
/// # Errors
///
/// For a saved `MSR[EE]` of 1, returns the refusal text in these cases:
/// - The MSR holds one of bits 48 to 63 that the PPU's interrupt entry
///   keeps, such as ME. lv1 clears each of these bits.
/// - The MSR holds one of bits 33 to 36 or 42 to 47. lv1 gives SRR1 the
///   whole MSR, and the PPU's interrupt entry clears these bits.
pub(crate) fn external_raise(msr: u64) -> Result<ExternalRaise, UnmodelledError> {
    if msr & MSR_EE == 0 {
        return Ok(ExternalRaise::Mediated);
    }
    if msr & EXTERNAL_INTERRUPT_MSR_CLEARED & !MSR_INTERRUPT_CLEARED != 0 {
        return Err(UnmodelledError::new(
            "an external interrupt on the return to a thread whose saved MSR holds a bit of 48 to \
             63 that lv1 clears and the PPU's interrupt entry keeps",
        ));
    }
    if msr & SRR1_INTERRUPT_INFO != 0 {
        return Err(UnmodelledError::new(
            "an external interrupt on the return to a thread whose saved MSR holds a bit that lv1 \
             gives SRR1 and the PPU's interrupt entry clears",
        ));
    }
    Ok(ExternalRaise::Deliver(ExternalDelivery {
        vector: EXTERNAL_INTERRUPT_VECTOR,
        msr: external_interrupt_msr(msr),
    }))
}

/// The result that a compare in lv1's vector puts in a CR field. The
/// field's SO bit is the caller's XER\[SO\].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare {
    /// LT.
    Less,
    /// GT.
    Greater,
    /// EQ.
    Equal,
}

/// Where lv1's return takes r11 and r12 from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnPair {
    /// These values.
    Values {
        /// The value for r11.
        r11: u64,
        /// The value for r12.
        r12: u64,
    },
    /// The SRR0 and SRR1 that the caller's `sc` set: the address after
    /// the `sc`, and the caller's MSR.
    SaveRestore,
}

/// What one of lv1's returns leaves in r0, r11, r12, CR, LR and CTR, and
/// whether the caller's reservation outlives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReturnRegisters {
    /// The value for r0.
    pub r0: u64,
    /// Where r11 and r12 come from.
    pub r11_r12: ReturnPair,
    /// The compare result in each CR field, CR0 first, or `None` for a
    /// field that keeps the caller's value.
    pub cr: [Option<Compare>; 8],
    /// The value for LR, or `None` where the caller keeps its LR.
    pub lr: Option<u64>,
    /// What the return leaves in CTR.
    pub ctr: ReturnCtr,
    /// Whether the return clears the reservation of the caller's thread.
    pub clears_reservation: bool,
}

/// What one of lv1's returns leaves in CTR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnCtr {
    /// The caller keeps its CTR.
    Kept,
    /// CTR gets this value.
    Value(u64),
    /// lv1 writes CTR, and CellGov does not know the value: no capture
    /// gives the live hypercall table of the firmware.
    Unknown,
}

/// The registers that the past-the-table return gives for hypercall
/// `number`, from a table at `table_base`.
///
/// The return gives these values:
/// - r0: [`CALLER_TSRL`].
/// - r11: `number` shifted left by 3 [OFW-4.93 lv1 a:0x0C3C].
/// - r12: the table base [OFW-4.93 lv1 a:0x0C30].
/// - CR0: the unsigned compare of `number` with the entry count
///   [OFW-4.93 lv1 a:0x0C34]. Every other CR field keeps its value.
///
/// The return writes no LR or CTR [OFW-4.93 lv1 a:0x0C44-0x0C58], so the
/// caller keeps both. The caller keeps its reservation too.
///
/// Facts: `lv1.interrupt.reservation_loss.5`, `lv1.interrupt.reservation_loss.7`.
pub(crate) fn past_the_table(number: u64, table_base: u32) -> ReturnRegisters {
    let mut cr = [None; 8];
    cr[0] = Some(unsigned_compare(number, HYPERCALL_TABLE_ENTRIES));
    ReturnRegisters {
        r0: CALLER_TSRL,
        r11_r12: ReturnPair::Values {
            r11: number << 3,
            r12: u64::from(table_base),
        },
        cr,
        lr: None,
        ctr: ReturnCtr::Kept,
        clears_reservation: false,
    }
}

/// The registers that the return through `hrfid` gives the caller, from
/// a hypervisor for the firmware version `firmware`.
///
/// The return gives these values:
/// - r0: [`CALLER_TSRL`].
/// - r11 and r12: the saved SRR0 and SRR1 [OFW-4.93 lv1 a:0x1038-0x103C].
/// - CR0: `EQ`, from the compare of the decrementer request with 0
///   [OFW-4.93 lv1 a:0x104C]. [`decrementer_cr0`] replaces it for a
///   return with a request.
/// - CR1: the signed compare of `MSR[PR]` with 1, where `problem_state`
///   gives `MSR[PR]` [OFW-4.93 lv1 a:0x0F9C].
/// - CR7: `GT`, except at a firmware of [`HRFID_KEEPS_CR7_FIRMWARE`].
/// - LR: [`HRFID_EARLY_LR`] at a firmware of [`HRFID_EARLY_LR_FIRMWARE`],
///   else [`HRFID_LR`].
/// - CTR: `ctr`, from
///   [`return_ctr`](cellgov_ps3_abi::lv1::table::return_ctr). Where it is
///   `None`, no capture gives the firmware's table, and the CTR is
///   [`ReturnCtr::Unknown`]. lv1's vector always moves the entry's code
///   address into CTR [OFW-4.93 lv1 a:0x0F68-0x0F80].
///
/// The return clears the caller's reservation, except at a firmware of
/// [`HRFID_EARLY_LR_FIRMWARE`].
///
/// A handler can also change CR1, CR5 and CR6, and it can clear the
/// reservation at each firmware. CellGov does not model those changes. At
/// a firmware whose vector no reading gives, the return is the 4.93
/// return.
///
/// Facts: `topic:lv1.interrupt.reservation_loss`.
pub(crate) fn table(
    problem_state: bool,
    firmware: Option<&str>,
    ctr: Option<u64>,
) -> ReturnRegisters {
    let keeps_cr7 = firmware.is_some_and(|fw| HRFID_KEEPS_CR7_FIRMWARE.contains(&fw));
    // Each firmware with the early LR has the early return. That return does
    // not call the lock function that the later returns call.
    let early = firmware.is_some_and(|fw| HRFID_EARLY_LR_FIRMWARE.contains(&fw));
    let mut cr = [None; 8];
    cr[0] = Some(Compare::Equal);
    cr[1] = Some(if problem_state {
        Compare::Equal
    } else {
        Compare::Less
    });
    if !keeps_cr7 {
        cr[7] = Some(Compare::Greater);
    }
    ReturnRegisters {
        r0: CALLER_TSRL,
        r11_r12: ReturnPair::SaveRestore,
        cr,
        lr: Some(if early { HRFID_EARLY_LR } else { HRFID_LR }),
        ctr: ctr.map_or(ReturnCtr::Unknown, ReturnCtr::Value),
        clears_reservation: !early,
    }
}

/// The registers that the return through `hrfid` gives a caller whose
/// external interrupt lv1 raises with `delivery`.
///
/// The registers are those of [`table`], except that r11 is the vector
/// and r12 is the new MSR.
///
/// Facts: `topic:lv1.dispatch.hrfid_return`, `topic:lv1.dispatch.external_interrupt_raise`.
pub(crate) fn delivering_table(
    problem_state: bool,
    firmware: Option<&str>,
    ctr: Option<u64>,
    delivery: ExternalDelivery,
) -> ReturnRegisters {
    ReturnRegisters {
        r11_r12: ReturnPair::Values {
            r11: delivery.vector,
            r12: delivery.msr,
        },
        ..table(problem_state, firmware, ctr)
    }
}

/// The CR0 that the `hrfid` return leaves in place of the `EQ` of
/// [`table`], or `None` for a return that writes no DEC = 0.
///
/// A return that writes DEC = 0 leaves `GT` [OFW-4.93 lv1 a:0x104C].
///
/// Facts: `lv1.dispatch.hrfid_return.cr0_with_decrementer_byte`.
pub(crate) fn decrementer_cr0(clears_decrementer: bool) -> Option<Compare> {
    clears_decrementer.then_some(Compare::Greater)
}

impl ThreadResume {
    /// The CR0 that the return leaves in place of the `EQ` of the answered
    /// `pause`, or `None` for a return that writes no DEC = 0.
    pub fn cr0(&self) -> Option<Compare> {
        decrementer_cr0(self.clears_decrementer)
    }
}

fn unsigned_compare(a: u64, b: u64) -> Compare {
    match a.cmp(&b) {
        std::cmp::Ordering::Less => Compare::Less,
        std::cmp::Ordering::Greater => Compare::Greater,
        std::cmp::Ordering::Equal => Compare::Equal,
    }
}

#[cfg(test)]
#[path = "tests/return_path_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/console_sc_return_registers_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/return_path_ctr_tests.rs"]
mod ctr_tests;

#[cfg(test)]
#[path = "tests/return_path_branch_registers_tests.rs"]
mod branch_register_tests;

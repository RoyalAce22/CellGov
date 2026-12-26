//! The MSR bits that make the floating-point and vector units available.

use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_FP, MSR_VXU};

use crate::exec::{invalid_form, PpuInterrupt};
use crate::instruction::{Facility, PpuInstruction};
use crate::state::PpuState;

/// The unavailable interrupt that `insn` takes on `state`, or `None` when
/// `insn` takes no unavailable interrupt.
///
/// A thread with no supervisor registers has no MSR, and runs every
/// instruction with both units available. An invalid form of a
/// floating-point load or store gives `None`, because its
/// illegal-instruction interrupt comes first.
///
/// [PPC-Book3 p:72 s:5.5.10] An attempt to execute a floating-point instruction, a floating-point load or store included, with MSR\[FP\] = 0 takes the floating-point unavailable interrupt.
/// [PPC-Book3 p:76 s:5.8] The illegal-instruction program interrupt of a floating-point load or store comes ahead of its unavailable interrupt.
/// [CBE-Handbook p:258 s:9.5.15] An attempt to execute a VXU instruction with MSR\[VXU\] = 0 takes the VXU unavailable interrupt.
///
/// Facts: `topic:hw.ppu.unit_bits`.
#[inline]
pub(crate) fn unavailable(insn: &PpuInstruction, state: &PpuState) -> Option<PpuInterrupt> {
    let msr = state.supervisor()?.msr;
    match insn.facility()? {
        Facility::FloatingPoint if msr & MSR_FP == 0 => invalid_form(insn)
            .is_none()
            .then_some(PpuInterrupt::FpUnavailable),
        Facility::Vector if msr & MSR_VXU == 0 => Some(PpuInterrupt::VxuUnavailable),
        Facility::FloatingPoint | Facility::Vector => None,
    }
}

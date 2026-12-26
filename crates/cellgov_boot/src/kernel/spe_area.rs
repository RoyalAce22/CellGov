//! The areas of the physical SPUs in the real address space of a kernel
//! run, and the stop of an access to one.
//!
//! After `enable_logical_spe`, the kernel maps the local store and the two
//! register areas of a physical SPU, and accesses them with loads and
//! stores. CellGov holds no SPU behind them. So the run declares each area
//! an unmodelled span, and an access there stops the run with the SPU and
//! the offset.

use cellgov_effects::FaultKind;
use cellgov_exec::ExecutionStepResult;
use cellgov_mem::{GuestMemory, MemError};
use cellgov_ppu::FAULT_UNMODELLED_STORAGE;
use cellgov_ps3_abi::lv1::spe::area::boot_spes;
use cellgov_ps3_abi::lv1::spe::{enable_logical_spe_handler, LOGICAL_SPE_AREA_SIZE};

/// An access of a hardware thread to the area of a physical SPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeAreaAccess {
    /// The PPE hardware thread that made the access.
    pub thread: u8,
    /// The address of the instruction that made the access, when the
    /// unit named it.
    pub pc: Option<u64>,
    /// The physical SPU, by the index that `enable_logical_spe` takes.
    pub spu: u64,
    /// The offset in the area of the first byte that the access reaches.
    pub offset: u64,
    /// The real address of that byte.
    pub real: u64,
    /// The effective address of that byte.
    pub ea: u64,
}

/// Each physical SPU that `enable_logical_spe` can give at `firmware`, by
/// index, with the real address of its area.
///
/// A firmware for which no source gives the handler or the areas has none.
fn areas(firmware: &str) -> impl Iterator<Item = (u64, u64)> + '_ {
    let spus = enable_logical_spe_handler(firmware).map_or(0, |handler| handler.spus);
    (0..spus).filter_map(move |spu| Some((spu, boot_spes(firmware)?.area(spu)?)))
}

/// Declares the area of each physical SPU at `firmware` an unmodelled span
/// of `mem`.
///
/// # Errors
///
/// Returns the refusal of [`GuestMemory::declare_unmodelled`] when an area
/// overlaps a region of `mem` or another span. The areas before it stay
/// declared.
pub(super) fn declare_spe_areas(mem: &mut GuestMemory, firmware: &str) -> Result<(), MemError> {
    areas(firmware).try_for_each(|(_, real)| mem.declare_unmodelled(real, LOGICAL_SPE_AREA_SIZE))
}

/// The access to a physical SPU's area that the fault `fault` of hardware
/// thread `thread` in `result` gives, or `None` for any other fault.
///
/// The fault counts when all of these hold:
/// - it is the PPU's stop at unmodelled storage;
/// - the step's diagnostics hold the access's effective and real
///   addresses;
/// - an area at `firmware` holds the real address.
pub(super) fn spe_area_access(
    firmware: &str,
    thread: u8,
    fault: FaultKind,
    result: &ExecutionStepResult,
) -> Option<SpeAreaAccess> {
    if fault != FaultKind::Guest(FAULT_UNMODELLED_STORAGE) {
        return None;
    }
    let diag = &result.local_diagnostics;
    let (ea, real) = (diag.faulting_ea?, diag.faulting_ra?);
    let (spu, offset) = areas(firmware).find_map(|(spu, base)| {
        let offset = real.checked_sub(base)?;
        (offset < LOGICAL_SPE_AREA_SIZE).then_some((spu, offset))
    })?;
    Some(SpeAreaAccess {
        thread,
        pc: diag.pc,
        spu,
        offset,
        real,
        ea,
    })
}

#[cfg(test)]
#[path = "tests/spe_area_tests.rs"]
mod tests;

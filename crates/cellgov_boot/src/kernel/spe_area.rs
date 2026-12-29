//! The areas of the physical SPUs in the real address space of a kernel
//! run, and the stop of an access to one.
//!
//! After `enable_logical_spe`, the kernel maps the local store and the two
//! register areas of a physical SPU, and accesses them with loads and
//! stores. The run puts a stopped SPU unit behind each area, and the kernel
//! starts the unit. The runtime answers the parts of [`SPU_AREA_WINDOWS`],
//! and the run declares the rest of the area unmodelled. An access that the
//! model does not answer stops the run with the SPU, the offset and the
//! cause.
//!
//! The privilege 1 registers of each SPU lie outside its area. The kernel
//! gets no page of them, and the hypervisor reads the windows of
//! [`SPU_PRIVILEGE_1_WINDOWS`].

use cellgov_core::{
    RefusedSpuAreaAccess, Runtime, RuntimeStep, SpuAreaBases, SpuAreaError, SpuAreaRefusal,
    SPU_AREA_LABEL, SPU_AREA_WINDOWS, SPU_PRIVILEGE_1_LABEL, SPU_PRIVILEGE_1_WINDOWS,
};
use cellgov_effects::FaultKind;
use cellgov_exec::ExecutionStepResult;
use cellgov_mem::{GuestMemory, MemError, PageSize, Region, RegionAccess};
use cellgov_ppu::{translate_mfc_address, FAULT_UNMODELLED_STORAGE};
use cellgov_ps3_abi::hw::spu_area::SPU_IMPLEMENTATION_REGISTERS;
use cellgov_ps3_abi::hw::spu_privilege_1::spu_privilege_1_area;
use cellgov_ps3_abi::lv1::spe::area::boot_spes;
use cellgov_ps3_abi::lv1::spe::{
    enable_logical_spe_handler, LOGICAL_SPE_AREA_SIZE, LOGICAL_SPE_PRIV2_OFFSET,
};
use cellgov_spu::SpuExecutionUnit;

/// Why CellGov stops at an access to the area of a physical SPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeAreaCause {
    /// The access reaches a byte outside each window. CellGov models
    /// nothing there and has no name for the byte.
    Unmodelled,
    /// The model of the area does not answer the access, or the access
    /// reaches an implementation-dependent register.
    Refused(SpuAreaRefusal),
}

/// An access of a hardware thread to the area of a physical SPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeAreaAccess {
    /// Why CellGov stops at the access.
    pub cause: SpeAreaCause,
    /// The PPE hardware thread that made the access.
    pub thread: u8,
    /// The address of the instruction that made the access, when the
    /// unit named it.
    pub pc: Option<u64>,
    /// The physical SPU, by the index that `enable_logical_spe` takes.
    pub spu: u64,
    /// The offset in the area of the first byte that the stop is about.
    pub offset: u64,
    /// The real address of that byte.
    pub real: u64,
    /// The effective address of that byte, or `None` when a window holds
    /// the byte: the effect of the step then holds only the real address.
    pub ea: Option<u64>,
}

/// Each physical SPU that `enable_logical_spe` can give at `firmware`, by
/// index, with the real address of its area.
///
/// A firmware for which no source gives the handler or the areas has none.
fn areas(firmware: &str) -> impl Iterator<Item = (u64, u64)> + '_ {
    let spus = enable_logical_spe_handler(firmware).map_or(0, |handler| handler.spus);
    (0..spus).filter_map(move |spu| Some((spu, boot_spes(firmware)?.area(spu)?)))
}

/// The real addresses of each physical SPU of [`areas`], by index.
fn bases(firmware: &str) -> impl Iterator<Item = (u64, SpuAreaBases)> + '_ {
    areas(firmware).filter_map(move |(spu, area)| {
        let spes = boot_spes(firmware)?;
        let privilege_1 = spu_privilege_1_area(spes.mmio_base, spes.chip_spe(spu)?);
        Some((spu, SpuAreaBases { area, privilege_1 }))
    })
}

/// A reserved region for each window of the areas at `firmware`, and for
/// each window of the privilege 1 areas of the same SPUs.
/// [`open_spe_areas`] maps the windows.
pub(super) fn spe_area_regions(firmware: &str) -> impl Iterator<Item = Region> + '_ {
    let reserved = |base: u64, len: u64, label| {
        Region::with_access(
            base,
            len as usize,
            label,
            PageSize::Page4K,
            RegionAccess::ReservedStrict,
        )
    };
    bases(firmware).flat_map(move |(_, at)| {
        let area = SPU_AREA_WINDOWS
            .into_iter()
            .map(move |(offset, len)| reserved(at.area + offset, len, SPU_AREA_LABEL));
        let privilege_1 = SPU_PRIVILEGE_1_WINDOWS
            .into_iter()
            .map(move |(offset, len)| {
                reserved(at.privilege_1 + offset, len, SPU_PRIVILEGE_1_LABEL)
            });
        area.chain(privilege_1)
    })
}

/// Declares an unmodelled span of `mem` over each part of the areas at
/// `firmware` that no window holds.
///
/// # Errors
///
/// Returns the refusal of [`GuestMemory::declare_unmodelled`] when a part
/// overlaps a region of `mem` or another span. The parts before it stay
/// declared.
pub(super) fn declare_spe_areas(mem: &mut GuestMemory, firmware: &str) -> Result<(), MemError> {
    for (_, real) in areas(firmware) {
        let mut from = 0;
        for (offset, len) in SPU_AREA_WINDOWS {
            mem.declare_unmodelled(real + from, offset - from)?;
            from = offset + len;
        }
        mem.declare_unmodelled(real + from, LOGICAL_SPE_AREA_SIZE - from)?;
    }
    Ok(())
}

/// Registers an SPU unit in `rt` for each area at `firmware`, and opens
/// the area over it. An MFC transfer then takes the time that the console's
/// captures give for a command of its direction and size from an SPU's own
/// queue. For a proxy command this time is CellGov's choice: no source gives
/// it.
///
/// Facts: `topic:hw.mfc.transfer_times`.
///
/// # Errors
///
/// Returns the refusal of [`Runtime::open_spu_area`], for example when the
/// memory of `rt` lacks a region of [`spe_area_regions`].
pub(super) fn open_spe_areas(rt: &mut Runtime, firmware: &str) -> Result<(), SpuAreaError> {
    rt.use_measured_dma_latency();
    bases(firmware).try_for_each(|(spu, at)| {
        let unit = rt.register_unit_with(SpuExecutionUnit::new);
        rt.open_spu_area(spu, at, unit, translate_mfc_address)
    })
}

/// The cause of a stop at `offset` of an area, which no window holds. An
/// implementation-dependent register gives a refusal with its name.
fn unmodelled_cause(offset: u64) -> SpeAreaCause {
    let register = offset.checked_sub(LOGICAL_SPE_PRIV2_OFFSET).and_then(|at| {
        SPU_IMPLEMENTATION_REGISTERS
            .into_iter()
            .find(|&(_, start, end)| (start..end).contains(&at))
    });
    register.map_or(SpeAreaCause::Unmodelled, |(name, ..)| {
        SpeAreaCause::Refused(SpuAreaRefusal::ImplementationRegister(name))
    })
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
        cause: unmodelled_cause(offset),
        thread,
        pc: diag.pc,
        spu,
        offset,
        real,
        ea: Some(ea),
    })
}

/// The access of hardware thread `thread` in the uncommitted `step` of
/// `rt` that the model of an area at `firmware` refuses, or `None`.
pub(super) fn refused_spe_area_access(
    rt: &Runtime,
    firmware: &str,
    thread: u8,
    step: &RuntimeStep,
) -> Option<SpeAreaAccess> {
    let RefusedSpuAreaAccess {
        pc,
        spu,
        offset,
        refusal,
    } = rt.refused_spu_area_access(step)?;
    let (_, base) = areas(firmware).find(|&(index, _)| index == spu)?;
    Some(SpeAreaAccess {
        cause: SpeAreaCause::Refused(refusal),
        thread,
        pc,
        spu,
        offset,
        real: base + offset,
        ea: None,
    })
}

#[cfg(test)]
#[path = "tests/spe_area_tests.rs"]
mod tests;

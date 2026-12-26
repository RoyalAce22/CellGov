//! The stop of a kernel run at an access to a byte of the GPU that CellGov
//! does not hold, or at an access that a register word of the GPU refuses.
//!
//! [`install_gpu_memory`](cellgov_lv1::install_gpu_memory) declares the
//! register words of the GPU. It also declares unmodelled each byte of the
//! GPU's registers and local memory that has no storage.

use cellgov_effects::FaultKind;
use cellgov_exec::ExecutionStepResult;
use cellgov_ppu::{FAULT_REFUSED_REGISTER, FAULT_UNMODELLED_STORAGE};
use cellgov_ps3_abi::lv1::gpu::{
    gpu_open_handler, GPU_LOCAL_MEMORY_BYTES, GPU_LOCAL_MEMORY_REAL, GPU_REGISTERS_BYTES,
    GPU_REGISTERS_REAL,
};

use super::device_mmio::DeviceMmioCause;

/// A window of the GPU in the real address space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuWindow {
    /// The GPU's registers, from [`GPU_REGISTERS_REAL`].
    Registers,
    /// The GPU's local memory, from [`GPU_LOCAL_MEMORY_REAL`].
    LocalMemory,
}

/// An access of a hardware thread to a byte of the GPU that CellGov does
/// not hold, or that a register word refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuAccess {
    /// Why CellGov stops at the access.
    pub cause: DeviceMmioCause,
    /// The PPE hardware thread that made the access.
    pub thread: u8,
    /// The address of the instruction that made the access, when the
    /// unit named it.
    pub pc: Option<u64>,
    /// The window that holds the byte.
    pub window: GpuWindow,
    /// The offset in the window of the first byte that the stop is about.
    pub offset: u64,
    /// The real address of that byte.
    pub real: u64,
    /// The effective address of that byte.
    pub ea: u64,
}

/// The window of the GPU that holds the real address `real`, and the
/// offset of `real` in it.
fn window_at(real: u64) -> Option<(GpuWindow, u64)> {
    [
        (
            GpuWindow::Registers,
            GPU_REGISTERS_REAL,
            GPU_REGISTERS_BYTES,
        ),
        (
            GpuWindow::LocalMemory,
            GPU_LOCAL_MEMORY_REAL,
            GPU_LOCAL_MEMORY_BYTES,
        ),
    ]
    .into_iter()
    .find_map(|(window, base, bytes)| {
        let offset = real.checked_sub(base)?;
        (offset < bytes).then_some((window, offset))
    })
}

/// The access to the GPU that the fault `fault` of hardware thread
/// `thread` in `result` gives, or `None` for any other fault.
///
/// The fault counts when all of these hold:
/// - it is the PPU's stop at unmodelled storage, or at an access that a
///   register word's model refuses;
/// - the step's diagnostics hold the access's effective and real
///   addresses;
/// - an lv1 image read shows the `gpu_open` handler of `firmware`, so the
///   run declares the windows of the GPU;
/// - a window of the GPU holds the real address.
pub(super) fn gpu_access(
    firmware: &str,
    thread: u8,
    fault: FaultKind,
    result: &ExecutionStepResult,
) -> Option<GpuAccess> {
    let cause = match fault {
        FaultKind::Guest(FAULT_UNMODELLED_STORAGE) => DeviceMmioCause::Unmodelled,
        FaultKind::Guest(FAULT_REFUSED_REGISTER) => DeviceMmioCause::Refused,
        _ => return None,
    };
    gpu_open_handler(firmware)?;
    let diag = &result.local_diagnostics;
    let (ea, real) = (diag.faulting_ea?, diag.faulting_ra?);
    let (window, offset) = window_at(real)?;
    Some(GpuAccess {
        cause,
        thread,
        pc: diag.pc,
        window,
        offset,
        real,
        ea,
    })
}

#[cfg(test)]
#[path = "tests/gpu_access_tests.rs"]
mod tests;

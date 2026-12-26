//! How far a kernel run from its entry came: its first process, and its
//! instructions and guest ticks.

use cellgov_core::Runtime;
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_PR;
use cellgov_time::GuestTicks;

/// The guest work of a run up to one point.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KernelWork {
    /// The instructions that both hardware threads retired.
    pub instructions: u64,
    /// The runtime's guest time.
    pub ticks: GuestTicks,
}

impl KernelWork {
    /// The work of `rt`, whose hardware threads run on `units`.
    pub(super) fn of<'u>(
        rt: &Runtime,
        units: impl IntoIterator<Item = &'u PpuExecutionUnit>,
    ) -> Self {
        Self {
            instructions: units
                .into_iter()
                .map(PpuExecutionUnit::retired_instructions)
                .sum(),
            ticks: rt.time(),
        }
    }
}

/// The kernel's entry into its first process: the first instruction of a run
/// that sets MSR\[PR\]. The 4.93 kernel does it with an `rfid`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirstProcess {
    /// The PPE hardware thread that entered the process.
    pub thread: u8,
    /// The effective address of the instruction that set MSR\[PR\], when the
    /// unit named it.
    pub from: Option<u64>,
    /// The effective address of the first problem-state instruction. In the
    /// 4.93 boot it lies outside the segments of the program's SELF.
    pub entry: u64,
    /// The runtime step that this instruction ended, counted from 1 over
    /// all units.
    pub step: usize,
    /// The work of the run up to the end of that step.
    pub work: KernelWork,
}

/// How far a kernel run from its entry came.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KernelProgress {
    /// The first process, or `None` when the kernel entered none.
    pub first_process: Option<FirstProcess>,
    /// The work of the run up to its stop.
    pub at_stop: KernelWork,
}

/// The address where `unit` runs problem-state code, or `None` when it is in
/// supervisor state.
///
/// A PPU step ends after an instruction that changes the MSR. So the first
/// step that gives an address here ended at the instruction that set
/// MSR\[PR\], and no problem-state instruction ran in it.
pub(super) fn problem_state_pc(unit: &PpuExecutionUnit) -> Option<u64> {
    let state = unit.state();
    (state.supervisor()?.msr & MSR_PR != 0).then_some(state.pc)
}

//! The hypercall a supervisor thread yielded.

use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::ppu::PPU_TIME_BASE_ORIGIN;
use cellgov_time::GuestTicks;

/// One hypercall: its number, its input registers and where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HypercallRequest {
    /// The unit that executed `sc`.
    pub unit: UnitId,
    /// The hypercall number, from r11.
    pub number: u64,
    /// r3 to r10, in that order.
    pub inputs: [u64; 8],
    /// The address of the `sc`.
    pub pc: u64,
    /// The link register at the `sc`. In a leaf function it is the
    /// return address into the function's caller.
    pub lr: u64,
    /// The PPE hardware thread the unit ran on, when the unit names one.
    pub thread: Option<u8>,
    /// Whether the caller was in problem state, `MSR[PR]` = 1.
    pub problem_state: bool,
    /// The guest time of the call.
    pub tick: GuestTicks,
    /// The highest time base that any unit read before the call. The
    /// caller's own reads are among them.
    pub time_base: u64,
}

/// Whether the unit that executed `sc` takes the page table load of an
/// address space selection.
///
/// lv1 loads SDR1 and HID6\[LB\] on the calling thread as part of the
/// selection, so the selection and the load succeed or fail together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallerTranslation {
    /// The unit holds SDR1 and HID6 and takes the load.
    Loads,
    /// The unit holds no supervisor registers and refuses the load.
    Refuses,
}

impl HypercallRequest {
    /// The value of input register `reg`, one of r3 to r10.
    ///
    /// # Panics
    ///
    /// Panics when `reg` is outside 3 to 10.
    pub fn r(&self, reg: usize) -> u64 {
        self.inputs[reg - 3]
    }

    /// The time base that an lv1 `mftb` reads on the calling thread: the
    /// later of these time bases:
    /// - the time base of [`Self::tick`];
    /// - [`Self::time_base`], so the read never trails a read before it.
    ///
    /// lv1 repeats a read whose low word is 0
    /// [OFW-4.93 lv1 a:0x2F77B0-0x2F77B8]. For such a time base, this method
    /// returns the next one.
    ///
    /// [CBE-Handbook p:376 s:13.2.2] A value read from the TB register is never below an earlier read, except at the wrap from 2^64 - 1 to 0.
    pub fn read_time_base(&self) -> u64 {
        let time_base = PPU_TIME_BASE_ORIGIN
            .wrapping_add(cellgov_time::ticks_to_tb(self.tick.raw()))
            .max(self.time_base);
        if time_base as u32 == 0 {
            time_base + 1
        } else {
            time_base
        }
    }
}

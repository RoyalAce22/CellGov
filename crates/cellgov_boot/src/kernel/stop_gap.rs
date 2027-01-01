//! The gap behind the stop of a kernel run.

use cellgov_diag::{Gap, System};
use cellgov_effects::FaultKind;
use cellgov_ppu::{FAULT_DEVICE_OWNED_STORAGE, FAULT_DEVICE_OWNED_TABLE, FAULT_UNSOURCED_STORAGE};

use super::{DeviceMmioCause, DeviceOwnedCause, GpuWindow, KernelRunStop, SpeAreaCause};

impl KernelRunStop {
    /// The part that CellGov does not model, or `None` for a stop of another
    /// cause.
    pub fn gap(&self) -> Option<Gap> {
        match self {
            Self::Refused(refusal) => refusal.gap(),
            Self::SpuMfc(refused) => Some(refused.stop.gap()),
            Self::GpuCommand(refused) => Some(refused.stop.gap()),
            Self::Fault {
                unmodelled_state: Some(state),
                ..
            } => Some(Gap::not_modelled(System::Ppu, state)),
            Self::Fault { fault, .. } => cellgov_ppu::fault_gap(*fault),
            Self::UnitFault { fault, .. } => cellgov_spu::fault_gap(*fault),
            Self::DeviceMmio(access) => Some(Gap::not_modelled(
                System::Mmio,
                match access.cause {
                    DeviceMmioCause::Unmodelled => "a device register",
                    DeviceMmioCause::Refused => "this form of access to a device register",
                },
            )),
            Self::DeviceOwned(access) => ppu_gap(match access.cause {
                DeviceOwnedCause::Storage { .. } => FAULT_DEVICE_OWNED_STORAGE,
                DeviceOwnedCause::Table => FAULT_DEVICE_OWNED_TABLE,
            }),
            Self::Gpu(access) => Some(Gap::not_modelled(
                System::Gpu,
                match (access.window, access.cause) {
                    (GpuWindow::Registers, DeviceMmioCause::Unmodelled) => "a GPU register",
                    (GpuWindow::Registers, DeviceMmioCause::Refused) => {
                        "this form of access to a GPU register"
                    }
                    (GpuWindow::LocalMemory, DeviceMmioCause::Unmodelled) => {
                        "a byte of the GPU's local memory"
                    }
                    (GpuWindow::LocalMemory, DeviceMmioCause::Refused) => {
                        "this form of access to the GPU's local memory"
                    }
                },
            )),
            Self::SpeArea(access) => Some(match access.cause {
                SpeAreaCause::Unmodelled => {
                    Gap::not_modelled(System::Spu, "a byte of an SPU's area")
                }
                SpeAreaCause::Refused(refusal) => refusal.gap(),
            }),
            Self::Unsourced { .. } => ppu_gap(FAULT_UNSOURCED_STORAGE),
            Self::HostWriteUnsettled(_)
            | Self::NoWake { .. }
            | Self::StepCap
            | Self::Step(_)
            | Self::Commit { .. } => None,
        }
    }
}

fn ppu_gap(code: u32) -> Option<Gap> {
    cellgov_ppu::fault_gap(FaultKind::Guest(code))
}

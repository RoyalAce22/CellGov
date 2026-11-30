//! The stop of a kernel run at a byte that a device owns: the access,
//! its addresses, and the device whose register file owns the byte.

use cellgov_core::Runtime;
use cellgov_effects::FaultKind;
use cellgov_exec::{ExecutionStepResult, LocalDiagnostics, YieldReason};
use cellgov_mem::GuestMemory;
use cellgov_ppu::exec::PpuFault;
use cellgov_ps3_abi::hw::ohci::HC_CONTROL;
use cellgov_ps3_abi::lv1::device_bus::mmio_region;
use cellgov_time::{Budget, InstructionCost};

use super::ohci_declare_tests::declared;
use super::ohci_start_memory_tests::started;
use super::*;
use crate::kernel::from_entry::fault_stop;
use crate::kernel::KernelRunStop;

/// The pc of the faulting instruction in this file.
const PC: u64 = 0x8000_0000_0024_F000;

/// The effective address of the owned byte in this file.
const EA: u64 = 0x8000_0000_0000_0080;

/// The real address of HccaFrameNumber in the HCCA that [`started`] maps
/// at real address 0. The controller owns it while it runs.
///
/// [OHCI p:34 s:4.4.1] HccaFrameNumber is at 80h of the HCCA.
const FRAME_NUMBER: u64 = 0x80;

/// The step result of the PPU stop `fault` at [`PC`].
fn faulted(fault: &PpuFault) -> ExecutionStepResult {
    let mut diag = LocalDiagnostics::with_pc(PC);
    fault.annotate(PC, &mut diag);
    ExecutionStepResult {
        yield_reason: YieldReason::Fault,
        consumed_cost: InstructionCost::new(0),
        local_diagnostics: diag,
        fault: Some(FaultKind::Guest(fault.guest_code())),
        syscall_args: None,
    }
}

/// The access that [`device_owned`] gives for `fault` of hardware thread
/// 1 in `mem`.
fn owned(fault: &PpuFault, mem: &GuestMemory) -> Option<DeviceOwnedAccess> {
    let result = faulted(fault);
    device_owned("4.93", 1, result.fault.unwrap(), &result, mem)
}

/// The access that a stop of hardware thread 1 at [`FRAME_NUMBER`] by
/// `cause` gives while the first 4.93 companion controller owns it.
fn frame_number_access(cause: DeviceOwnedCause) -> DeviceOwnedAccess {
    let region = *mmio_region("4.93", 1, 1, 0x301_0000).expect("the 4.93 OHCI region");
    DeviceOwnedAccess {
        cause,
        thread: 1,
        pc: Some(PC),
        real: FRAME_NUMBER,
        owners: vec![DeviceOwner {
            region,
            bus_address: region.address + HC_CONTROL,
        }],
    }
}

#[test]
fn an_access_to_an_hcca_byte_the_controller_owns_names_its_addresses_and_the_controller() {
    let (mem, _) = started();
    let fault = PpuFault::DeviceOwnedStorage {
        ea: EA,
        ra: FRAME_NUMBER,
    };
    assert_eq!(
        owned(&fault, &mem),
        Some(frame_number_access(DeviceOwnedCause::Storage { ea: EA }))
    );
}

#[test]
fn a_table_search_of_an_hcca_byte_the_controller_owns_names_the_real_address_and_the_controller() {
    let (mem, _) = started();
    let fault = PpuFault::DeviceOwnedTable { ra: FRAME_NUMBER };
    assert_eq!(
        owned(&fault, &mem),
        Some(frame_number_access(DeviceOwnedCause::Table))
    );
}

#[test]
fn an_owned_stop_at_a_byte_no_device_owns_in_the_memory_gives_no_access() {
    let fault = PpuFault::DeviceOwnedStorage {
        ea: EA,
        ra: FRAME_NUMBER,
    };
    assert_eq!(owned(&fault, &declared()), None);
}

#[test]
fn a_run_stops_at_an_owned_byte_with_the_owned_access() {
    let (mem, _) = started();
    let rt = Runtime::new(mem, Budget::new(1), 1);
    let fault = PpuFault::DeviceOwnedStorage {
        ea: EA,
        ra: FRAME_NUMBER,
    };
    let result = faulted(&fault);
    assert_eq!(
        fault_stop(&rt, "4.93", 1, result.fault.unwrap(), &result),
        KernelRunStop::DeviceOwned(frame_number_access(DeviceOwnedCause::Storage { ea: EA }))
    );
}

#[test]
fn a_run_stops_at_an_owned_stop_whose_byte_no_device_owns_as_a_fault() {
    let rt = Runtime::new(declared(), Budget::new(1), 1);
    let fault = PpuFault::DeviceOwnedStorage {
        ea: EA,
        ra: FRAME_NUMBER,
    };
    let result = faulted(&fault);
    let kind = result.fault.unwrap();
    assert_eq!(
        fault_stop(&rt, "4.93", 1, kind, &result),
        KernelRunStop::Fault {
            thread: 1,
            fault: kind,
            pc: Some(PC),
        }
    );
}

#[test]
fn an_unmodelled_storage_stop_at_an_owned_byte_gives_no_owned_access() {
    let (mem, _) = started();
    let fault = PpuFault::UnmodelledStorage {
        ea: EA,
        ra: FRAME_NUMBER,
    };
    assert_eq!(owned(&fault, &mem), None);
}

#[test]
fn a_refused_register_stop_at_an_owned_byte_gives_no_owned_access() {
    let (mem, _) = started();
    let fault = PpuFault::RefusedRegister {
        ea: EA,
        ra: FRAME_NUMBER,
    };
    assert_eq!(owned(&fault, &mem), None);
}

#[test]
fn an_owned_storage_stop_whose_diagnostics_hold_no_effective_address_gives_no_access() {
    let (mem, _) = started();
    let fault = PpuFault::DeviceOwnedStorage {
        ea: EA,
        ra: FRAME_NUMBER,
    };
    let mut result = faulted(&fault);
    result.local_diagnostics.faulting_ea = None;
    assert_eq!(
        device_owned("4.93", 1, result.fault.unwrap(), &result, &mem),
        None
    );
}

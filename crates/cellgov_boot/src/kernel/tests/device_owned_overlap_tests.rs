//! The stop of a kernel run at a byte that the register files of two
//! companion controllers both own names each controller.

use cellgov_effects::FaultKind;
use cellgov_exec::{ExecutionStepResult, LocalDiagnostics, YieldReason};
use cellgov_mem::GuestMemory;
use cellgov_ppu::exec::PpuFault;
use cellgov_ps3_abi::hw::ohci::HC_CONTROL;
use cellgov_ps3_abi::lv1::device_bus::mmio_region;
use cellgov_time::InstructionCost;

use super::ohci_declare_tests::{bases, declared};
use super::ohci_start_memory_tests::{prepare, start};
use super::*;

/// The pc of the faulting instruction in this file.
const PC: u64 = 0x8000_0000_0024_F000;

/// The real address of HccaFrameNumber in the HCCA that both controllers
/// map at real address 0.
///
/// [OHCI p:34 s:4.4.1] HccaFrameNumber is at 80h of the HCCA.
const FRAME_NUMBER: u64 = 0x80;

/// A declared memory in which both 4.93 companion controllers map their
/// HCCA at real address 0 and take the kernel's start store, so the owned
/// ranges of their register files are the same bytes.
fn both_started() -> GuestMemory {
    let mut mem = declared();
    for index in 0..2 {
        let base = prepare(&mut mem, index);
        start(&mut mem, base);
    }
    mem
}

/// The owner of a byte through the HcControl register file of the 4.93
/// companion controller at bus 1 device `device` in region `address`.
fn controller(device: u64, address: u64) -> DeviceOwner {
    let region = *mmio_region("4.93", 1, device, address).expect("the 4.93 OHCI region");
    DeviceOwner {
        region,
        bus_address: region.address + HC_CONTROL,
    }
}

/// The access that [`device_owned`] gives for a page table search of
/// hardware thread 1 at the real address `ra` in `mem`.
fn table_stop(mem: &GuestMemory, ra: u64) -> Option<DeviceOwnedAccess> {
    let fault = PpuFault::DeviceOwnedTable { ra };
    let mut diag = LocalDiagnostics::with_pc(PC);
    fault.annotate(PC, &mut diag);
    let result = ExecutionStepResult {
        yield_reason: YieldReason::Fault,
        consumed_cost: InstructionCost::new(0),
        local_diagnostics: diag,
        fault: Some(FaultKind::Guest(fault.guest_code())),
        syscall_args: None,
    };
    device_owned("4.93", 1, result.fault.unwrap(), &result, mem)
}

#[test]
fn both_controllers_own_the_hcca_bytes_they_share() {
    let mem = both_started();
    let controls: Vec<u64> = bases().iter().take(2).map(|b| b + HC_CONTROL).collect();
    assert_eq!(mem.owners_of(FRAME_NUMBER), controls);
    // [OHCI p:34 s:4.4.1] the 116 bytes reserved for HC end at FCh.
    assert_eq!(mem.owners_of(0xFB), controls);
    assert_eq!(mem.owners_of(0xFC), Vec::<u64>::new());
}

#[test]
fn a_stop_at_a_byte_two_controllers_own_names_both_in_bus_address_order() {
    let mem = both_started();
    let access = table_stop(&mem, FRAME_NUMBER).expect("an owned access");
    assert_eq!(
        access,
        DeviceOwnedAccess {
            cause: DeviceOwnedCause::Table,
            thread: 1,
            pc: Some(PC),
            real: FRAME_NUMBER,
            owners: vec![controller(1, 0x301_0000), controller(2, 0x302_0000)],
        }
    );
}

#[test]
fn a_stop_at_a_byte_only_one_started_controller_owns_names_only_that_controller() {
    let mut mem = declared();
    let base = prepare(&mut mem, 0);
    start(&mut mem, base);
    prepare(&mut mem, 1);
    let access = table_stop(&mem, FRAME_NUMBER).expect("an owned access");
    assert_eq!(access.owners, vec![controller(1, 0x301_0000)]);
}

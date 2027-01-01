use cellgov_core::Runtime;
use cellgov_exec::{LocalDiagnostics, YieldReason};
use cellgov_lv1::install_gpu_memory;
use cellgov_mem::GuestMemory;
use cellgov_ppu::exec::PpuFault;
use cellgov_time::{Budget, InstructionCost};

use super::*;
use crate::kernel::from_entry::fault_stop;
use crate::kernel::KernelRunStop;

const PC: u64 = 0x8000_0000_0003_7E64;
const EA: u64 = 0x8000_0000_E030_4024;

/// The stop of a run at `firmware` whose hardware thread 1 takes `fault`.
fn stop_at(firmware: &str, fault: &PpuFault) -> KernelRunStop {
    let rt = Runtime::new(GuestMemory::new(0x1000), Budget::new(1), 1);
    let mut diag = LocalDiagnostics::with_pc(PC);
    fault.annotate(PC, &mut diag);
    let kind = FaultKind::Guest(fault.guest_code());
    let result = ExecutionStepResult {
        yield_reason: YieldReason::Fault,
        consumed_cost: InstructionCost::new(0),
        local_diagnostics: diag,
        fault: Some(kind),
        syscall_args: None,
    };
    fault_stop(&rt, firmware, 1, kind, &result)
}

#[test]
fn each_unmodelled_span_of_the_gpu_stops_with_its_window_and_the_offset() {
    let mut mem = GuestMemory::new(0x1000);
    install_gpu_memory(&mut mem, "4.93").expect("the GPU's memory");
    let ends: Vec<u64> = mem
        .unmodelled_spans()
        .iter()
        .flat_map(|&(start, end)| [start, end - 1])
        .collect();
    // Facts: `topic:lv1.gpu.real_addresses`.
    let windows = [
        (GpuWindow::Registers, 0x280_0000_0000, 0x200_0000),
        (GpuWindow::LocalMemory, 0x280_8000_0000, 0x1000_0000),
    ];
    // The first and the last unmodelled byte of each window. The first one
    // of the local memory is the end of the first context's notifiers.
    for end in [
        0x280_0000_0000,
        0x280_01FF_FFFF,
        0x280_8FE0_1200,
        0x280_8FFF_FFFF,
    ] {
        assert!(ends.contains(&end), "{end:#x}");
    }
    for real in ends {
        let (window, base, _) = windows
            .into_iter()
            .find(|&(_, base, bytes)| (base..base + bytes).contains(&real))
            .expect("a window");
        let faults = [
            (
                PpuFault::UnmodelledStorage { ea: EA, ra: real },
                DeviceMmioCause::Unmodelled,
            ),
            (
                PpuFault::RefusedRegister { ea: EA, ra: real },
                DeviceMmioCause::Refused,
            ),
        ];
        for (fault, cause) in faults {
            let expected = KernelRunStop::Gpu(GpuAccess {
                cause,
                thread: 1,
                pc: Some(PC),
                window,
                offset: real - base,
                real,
                ea: EA,
            });
            assert_eq!(stop_at("4.93", &fault), expected, "{real:#x} {cause:?}");
        }
    }
}

#[test]
fn an_address_outside_the_gpu_another_fault_or_another_firmware_is_no_gpu_stop() {
    let storage = |ra| PpuFault::UnmodelledStorage { ea: EA, ra };
    let cases = [
        ("4.93", storage(0x27F_FFFF_FFFF)),
        ("4.93", storage(0x280_0200_0000)),
        ("4.93", storage(0x280_7FFF_FFFF)),
        ("4.93", storage(0x280_9000_0000)),
        (
            "4.93",
            PpuFault::DeviceOwnedStorage {
                ea: EA,
                ra: GPU_REGISTERS_REAL,
            },
        ),
        // No read of an lv1 image shows the GPU open of 4.92.
        ("4.92", storage(GPU_REGISTERS_REAL)),
    ];
    for (firmware, fault) in cases {
        let expected = KernelRunStop::Fault {
            thread: 1,
            fault: FaultKind::Guest(fault.guest_code()),
            unmodelled_state: None,
            pc: Some(PC),
        };
        assert_eq!(stop_at(firmware, &fault), expected, "{firmware} {fault:?}");
    }
}

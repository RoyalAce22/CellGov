use cellgov_core::Runtime;
use cellgov_exec::{LocalDiagnostics, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ppu::exec::PpuFault;
use cellgov_time::{Budget, InstructionCost};

use super::*;
use crate::kernel::from_entry::fault_stop;
use crate::kernel::KernelRunStop;

const PC: u64 = 0x8000_0000_0003_7E64;
const EA: u64 = 0x8000_0000_E030_4024;

/// The real address of the area of each physical SPU of the kernel, by
/// index: the areas of SPEs 6, 7, 5, 1, 0 and 2 of the chip, at n *
/// 0x80000 [CBE-Handbook p:122 s:5.1].
const AREAS: [u64; 6] = [
    0x200_0030_0000,
    0x200_0038_0000,
    0x200_0028_0000,
    0x200_0008_0000,
    0x200_0000_0000,
    0x200_0010_0000,
];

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

/// The stop of a 4.93 run whose hardware thread 1 takes `fault`.
fn stop_at(fault: &PpuFault) -> KernelRunStop {
    let rt = Runtime::new(GuestMemory::new(0x1000), Budget::new(1), 1);
    let result = faulted(fault);
    fault_stop(&rt, "4.93", 1, result.fault.expect("a fault"), &result)
}

#[test]
fn the_windows_and_the_spans_cover_the_areas_of_the_kernels_six_spus_and_no_other() {
    let mut areas = AREAS.map(|area| (area, area + 0x8_0000)).to_vec();
    areas.sort_unstable();
    // No source gives the areas of 4.92.
    for (firmware, expected) in [("4.92", vec![]), ("4.93", areas)] {
        let regions: Vec<Region> = spe_area_regions(firmware)
            .filter(|r| r.label() == SPU_AREA_LABEL)
            .collect();
        let mut parts: Vec<(u64, u64)> = regions
            .iter()
            .map(|r| (r.base(), r.base() + r.size()))
            .collect();
        let mut mem = GuestMemory::from_regions(regions).expect(firmware);
        declare_spe_areas(&mut mem, firmware).expect(firmware);
        parts.extend(mem.unmodelled_spans());
        parts.sort_unstable();
        let mut covered: Vec<(u64, u64)> = Vec::new();
        for (start, end) in parts {
            match covered.last_mut() {
                // Two areas touch at a multiple of the area size.
                Some(last) if last.1 == start && !start.is_multiple_of(0x8_0000) => last.1 = end,
                _ => covered.push((start, end)),
            }
        }
        assert_eq!(covered, expected, "{firmware}");
    }
}

#[test]
fn the_hypervisor_finds_the_status_registers_of_each_spu_at_its_chip_address() {
    let mut mem = GuestMemory::from_regions(spe_area_regions("4.93").collect()).expect("regions");
    declare_spe_areas(&mut mem, "4.93").expect("spans");
    let mut rt = Runtime::new(mem, Budget::new(1), 1);
    open_spe_areas(&mut rt, "4.93").expect("areas");
    // The privilege 1 areas of SPEs 6, 7, 5, 1, 0 and 2 of the chip, at
    // x'40 0000' + n * x'2000' [CBE-Handbook p:123 s:5.1.2].
    let expected = [
        0x200_0040_C000,
        0x200_0040_E000,
        0x200_0040_A000,
        0x200_0040_2000,
        0x200_0040_0000,
        0x200_0040_4000,
    ];
    let bases: Vec<u64> = bases("4.93").map(|(_, at)| at.privilege_1).collect();
    assert_eq!(bases, expected);
    for base in bases {
        // INT_Stat_class0 to INT_Stat_class2 [CBEA p:292 s:A.2]. An SPU
        // that never ran has only the mailbox threshold bit, bit 59 of
        // class 2 [CBEA p:276 s:21.7.3], which an inbound mailbox below its
        // threshold sets [CBEA p:268 s:21.5.3].
        // Facts: `hw.spu.area_reset.interrupt_status`,
        // `hw.spu.privilege_1.idle_class_2`.
        let range = ByteRange::new(GuestAddr::new(base + 0x140), 24).expect("range");
        let words = rt.memory().read(range).expect("status registers");
        assert_eq!(words[..23], [0; 23], "{base:#x}");
        assert_eq!(words[23], 0x10, "{base:#x}");
    }
}

#[test]
fn an_access_to_an_area_stops_with_the_spu_and_the_offset() {
    for (spu, area) in (0u64..).zip(AREAS) {
        for offset in [0, 0x4_4024, 0x7_FFFF] {
            let real = area + offset;
            let stop = stop_at(&PpuFault::UnmodelledStorage { ea: EA, ra: real });
            let access = SpeAreaAccess {
                cause: SpeAreaCause::Unmodelled,
                thread: 1,
                pc: Some(PC),
                spu,
                offset,
                real,
                ea: Some(EA),
            };
            assert_eq!(stop, KernelRunStop::SpeArea(access));
        }
    }
}

#[test]
fn an_address_in_no_area_or_another_fault_is_no_spe_area_stop() {
    // SPEs 3 and 4 of the chip are no SPU of the kernel.
    let storage = |ra| PpuFault::UnmodelledStorage { ea: EA, ra };
    let faults = [
        storage(0x200_0018_0000),
        storage(0x200_0020_0000),
        storage(0x200_0040_0000),
        storage(0x1FF_FFFF_FFFF),
        PpuFault::DeviceOwnedStorage {
            ea: EA,
            ra: AREAS[0],
        },
    ];
    for fault in faults {
        let expected = KernelRunStop::Fault {
            thread: 1,
            fault: FaultKind::Guest(fault.guest_code()),
            unmodelled_state: None,
            pc: Some(PC),
        };
        assert_eq!(stop_at(&fault), expected, "{fault:?}");
    }
}

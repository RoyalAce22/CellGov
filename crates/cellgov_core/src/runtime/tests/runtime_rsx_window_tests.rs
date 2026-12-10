//! `sys_rsx_context_allocate` maps its context window in the caller's
//! space when it commits: the control block with the host's window
//! access, the driver-info and reports blocks read-write, each in a
//! region of its own.

use super::*;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region, RegionAccess};
use cellgov_ps3_abi::lv2::memory::page_size;
use cellgov_ps3_abi::lv2::rsx::region;
use cellgov_ps3_abi::lv2::syscall::{MEMORY_ALLOCATE, SYS_RSX_CONTEXT_ALLOCATE};

fn syscall(rt: &mut Runtime, args: &[u64]) {
    let mut syscall_args = [0u64; 9];
    syscall_args[..args.len()].copy_from_slice(args);
    rt.registry_mut().register_with(|id| Lv2SyscallEmitterUnit {
        id,
        steps: Cell::new(0),
        syscall_args,
    });
    let mut s = rt.step().unwrap();
    rt.commit_step(&mut s).unwrap();
}

fn region_at(rt: &Runtime, addr: u64) -> (&'static str, RegionAccess) {
    let r = rt
        .memory()
        .containing_region(addr, 4)
        .expect("the address is mapped");
    (r.label(), r.access())
}

#[test]
fn a_context_allocate_maps_its_window_past_the_held_granule() {
    let mem = GuestMemory::from_regions(vec![Region::new(0, 0x10000, "flat", PageSize::Page4K)])
        .expect("one region");
    let mut rt = Runtime::new(mem, Budget::new(1), 100);
    rt.set_rsx_window_access(RegionAccess::ReservedZeroReadable);
    // The host area takes the lowest granule, as libgcm's does.
    syscall(
        &mut rt,
        &[MEMORY_ALLOCATE, 0x10_0000, page_size::FLAG_1M, 0x100],
    );
    assert!(
        rt.memory().containing_region(0x6010_0000, 4).is_none(),
        "nothing is mapped where the window opens before 670"
    );
    syscall(
        &mut rt,
        &[SYS_RSX_CONTEXT_ALLOCATE, 0x200, 0x208, 0x210, 0x218],
    );

    let control = u64::from_be_bytes(
        rt.memory()
            .read(ByteRange::new(GuestAddr::new(0x208), 8).unwrap())
            .as_deref()
            .expect("the dma control out word")
            .try_into()
            .expect("8 bytes"),
    );
    assert_eq!(control, 0x6010_0000);
    assert_eq!(
        region_at(&rt, control + 0x40),
        (
            crate::rsx::CONTROL_REGION,
            RegionAccess::ReservedZeroReadable
        ),
        "the control block takes the host's window access"
    );
    // (address, region label). Sorted by address.
    let rows = [
        (
            control + u64::from(region::DRIVER_INFO_OFFSET),
            crate::rsx::CONTEXT_REGION,
        ),
        (
            control + u64::from(region::DRIVER_INFO_OFFSET + region::DRIVER_INFO_BACKED_SIZE) - 4,
            crate::rsx::CONTEXT_REGION,
        ),
        (
            control + u64::from(region::REPORTS_OFFSET),
            crate::rsx::REPORTS_REGION,
        ),
        (
            control + u64::from(region::REPORTS_OFFSET + region::REPORTS_BACKED_SIZE) - 4,
            crate::rsx::REPORTS_REGION,
        ),
    ];
    for (addr, label) in rows {
        assert_eq!(
            region_at(&rt, addr),
            (label, RegionAccess::ReadWrite),
            "0x{addr:x}"
        );
    }
    // The first word past each block's backed storage, and past the
    // window. Sorted by address.
    let unmapped = [
        region::DRIVER_INFO_OFFSET + region::DRIVER_INFO_BACKED_SIZE,
        region::REPORTS_OFFSET + region::REPORTS_BACKED_SIZE,
        region::CONTEXT_RESERVATION,
    ];
    for offset in unmapped {
        let addr = control + u64::from(offset);
        assert!(
            rt.memory().containing_region(addr, 4).is_none(),
            "nothing is mapped at 0x{addr:x}"
        );
    }
}

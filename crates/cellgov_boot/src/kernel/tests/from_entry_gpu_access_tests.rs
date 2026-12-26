use cellgov_ps3_abi::lv1::call::{GPU_DEVICE_MAP, GPU_OPEN};

use super::device_mmio::access_program;
use super::page_table::{hypercall, li, DATA_PAGE, ESID_EA};
use super::*;
use crate::kernel::{GpuAccess, GpuWindow};

#[test]
fn an_access_through_a_page_of_a_gpu_device_stops_at_the_gpu_with_both_addresses() {
    const LWZ: u32 = 32 << 26;
    const STW: u32 = 36 << 26;
    const OFFSET: u32 = 0x40;
    // Each row: the device, the access, the window, and the offset and the
    // real address of the device's region.
    // Facts: `topic:lv1.gpu.device_table`.
    let cases = [
        (3, LWZ, GpuWindow::Registers, 0x100_0000, 0x280_0100_0000),
        (8, STW, GpuWindow::LocalMemory, 0xFF1_0000, 0x280_8FF1_0000),
    ];
    for (device, access, window, offset, real) in cases {
        let mut map_region = vec![li(3, 0)];
        map_region.extend(hypercall(GPU_OPEN));
        map_region.push(li(3, device));
        map_region.extend(hypercall(GPU_DEVICE_MAP));
        let (code, at) = access_program(&map_region, access, OFFSET);
        let run = run_kernel_from_entry(&kernel_elf(&code), "4.93", 10_000).unwrap();
        let expected = KernelRunStop::Gpu(GpuAccess {
            thread: 0,
            pc: Some(ENTRY + 4 * at as u64),
            window,
            offset: offset + u64::from(OFFSET),
            real: real + u64::from(OFFSET),
            ea: u64::from((ESID_EA << 16) | DATA_PAGE | OFFSET),
        });
        assert_eq!(run.stop, expected, "device {device}");
    }
}

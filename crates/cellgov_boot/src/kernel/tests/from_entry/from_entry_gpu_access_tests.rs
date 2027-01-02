use cellgov_core::{GpuCommandStop, RefusedGpuCommand};
use cellgov_lv1::{GpuIoError, HypercallRefusal};
use cellgov_ps3_abi::lv1::call::{
    GPU_CONTEXT_ALLOCATE, GPU_CONTEXT_ATTRIBUTE, GPU_DEVICE_MAP, GPU_MEMORY_ALLOCATE, GPU_OPEN,
};

use super::device_mmio::access_program;
use super::page_table::{hypercall, li, lis, mr, DATA_PAGE, ESID_EA, STOP_CALL};
use super::*;
use crate::kernel::{DeviceMmioCause, GpuAccess, GpuWindow, KernelRun};

const LWZ: u32 = 32 << 26;
const STW: u32 = 36 << 26;

/// The run of a program that opens the GPU, maps `device` and runs `access`.
///
/// The access is at `offset` in the first page of the device. The `usize`
/// is the index of the access in the program.
fn run_at(device: u32, access: u32, offset: u32) -> (KernelRun, usize) {
    let mut map_region = vec![li(3, 0)];
    map_region.extend(hypercall(GPU_OPEN));
    map_region.push(li(3, device));
    map_region.extend(hypercall(GPU_DEVICE_MAP));
    let (code, at) = access_program(&map_region, access, offset);
    let run = run_kernel_from_entry(&kernel_elf(&code), "4.93", 10_000).unwrap();
    (run, at)
}

#[test]
fn an_access_through_a_page_of_a_gpu_device_stops_at_the_gpu_with_both_addresses() {
    use DeviceMmioCause::{Refused, Unmodelled};
    use GpuWindow::{LocalMemory, Registers};
    // Each row: the device, the access and its offset in the page, the
    // cause, the window, and the offset and the real address of the page.
    // Each store of the program stores 0, which is no kick of an audio
    // channel. No load of the program is a load of the kernel's audio driver.
    // Facts: `topic:lv1.gpu.device_table`.
    let cases = [
        (
            (1, STW, 0x40),
            Unmodelled,
            LocalMemory,
            0xFF2_0000,
            0x280_8FF2_0000,
        ),
        (
            (2, STW, 0x210),
            Refused,
            Registers,
            0x8_0000,
            0x280_0008_0000,
        ),
        (
            (2, LWZ, 0x210),
            Refused,
            Registers,
            0x8_0000,
            0x280_0008_0000,
        ),
        (
            (2, STW, 0x104),
            Unmodelled,
            Registers,
            0x8_0000,
            0x280_0008_0000,
        ),
        (
            (3, LWZ, 0x40),
            Unmodelled,
            Registers,
            0x100_0000,
            0x280_0100_0000,
        ),
    ];
    for ((device, access, at_offset), cause, window, offset, real) in cases {
        let (run, at) = run_at(device, access, at_offset);
        let expected = KernelRunStop::Gpu(GpuAccess {
            cause,
            thread: 0,
            pc: Some(ENTRY + 4 * at as u64),
            window,
            offset: offset + u64::from(at_offset),
            real: real + u64::from(at_offset),
            ea: u64::from((ESID_EA << 16) | DATA_PAGE | at_offset),
        });
        assert_eq!(run.stop, expected, "device {device} at {at_offset:#x}");
    }
}

#[test]
fn a_store_to_put_that_starts_no_known_command_stops_at_the_gpu_command() {
    let put = 0x280_00C0_0040;
    let no_set_up = GpuCommandStop::WordStore {
        address: put,
        length: 4,
    };
    let no_page = GpuCommandStop::Read {
        offset: 0x1000,
        error: GpuIoError::NoPage,
    };
    // Each row: whether the program sets up the FIFO at 0x1000 before it
    // stores 0 in PUT, GET at the stop and the reason.
    let rows = [(false, 0, no_set_up), (true, 0x1000, no_page)];
    for (set_up, get, stop) in rows {
        let mut code = vec![li(3, 0)];
        code.extend(hypercall(GPU_OPEN));
        code.extend([lis(3, 0x10), li(4, 0), li(5, 0), li(6, 0), li(7, 0)]);
        code.extend(hypercall(GPU_MEMORY_ALLOCATE));
        code.extend([mr(3, 4), li(4, 0x820)]);
        code.extend(hypercall(GPU_CONTEXT_ALLOCATE));
        code.push(mr(24, 5));
        if set_up {
            code.extend([mr(3, 4), li(4, 1), li(5, 0x1000), li(6, 0x1000), li(7, 0)]);
            code.extend(hypercall(GPU_CONTEXT_ATTRIBUTE));
        }
        code.push(mr(4, 24));
        let (code, _) = access_program(&code, STW, 0x40);
        let run = run_kernel_from_entry(&kernel_elf(&code), "4.93", 10_000).unwrap();
        let refused = RefusedGpuCommand { slot: 0, get, stop };
        assert_eq!(run.stop, KernelRunStop::GpuCommand(refused), "{set_up}");
    }
}

#[test]
fn an_access_that_a_gpu_device_takes_does_not_stop_the_run() {
    // The interrupt enable of the DMA channels, and the word of entry 3 of
    // device 8, which the shell stores [OFW-4.93 vsh/module/vsh.self a:0x3F940-0x3F95C].
    let accesses = [(2, STW, 0x140), (8, LWZ, 0x30), (8, STW, 0x30)];
    for (device, access, offset) in accesses {
        let (run, _) = run_at(device, access, offset);
        let KernelRunStop::Refused(HypercallRefusal::Unmodelled { number, .. }) = run.stop else {
            panic!("device {device} at {offset:#x}: {:?}", run.stop);
        };
        assert_eq!(number, STOP_CALL, "device {device} at {offset:#x}");
    }
}

//! A census stop at an access to the GPU names the window, the offset and
//! each address of the access.

use super::*;

#[test]
fn a_gpu_stop_names_the_window_the_offset_and_each_address() {
    const PC: Option<u64> = Some(0x8000_0000_0003_7E64);
    let cases = [
        (
            GpuWindow::LocalMemory,
            0x280_8000_0000,
            PC,
            "an access to offset 0x1234 of the GPU's local memory, real address 0x28080001234 \
             and EA 0x80000000e0304234, by hardware thread 1 at pc 0x8000000000037e64, which \
             CellGov does not model",
        ),
        (
            GpuWindow::Registers,
            0x280_0000_0000,
            None,
            "an access to offset 0x1234 of the GPU's registers, real address 0x28000001234 and \
             EA 0x80000000e0304234, by hardware thread 1, which CellGov does not model",
        ),
    ];
    for (window, base, pc, expected) in cases {
        let stop = KernelRunStop::Gpu(GpuAccess {
            thread: 1,
            pc,
            window,
            offset: 0x1234,
            real: base + 0x1234,
            ea: 0x8000_0000_E030_4234,
        });
        assert_eq!(stop_text(&stop), expected, "{window:?}");
    }
}

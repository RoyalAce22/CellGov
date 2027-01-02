//! A census stop at an access to the GPU names the window, the offset, each
//! address of the access and why the run stops.

use cellgov_boot::kernel::{DeviceMmioCause, GpuAccess, GpuWindow};

use super::tests::stop_text;
use cellgov_boot::kernel::KernelRunStop;

#[test]
fn a_gpu_stop_names_the_window_the_offset_each_address_and_the_cause() {
    const PC: Option<u64> = Some(0x8000_0000_0003_7E64);
    let cases = [
        (
            GpuWindow::LocalMemory,
            0x280_8000_0000,
            PC,
            DeviceMmioCause::Unmodelled,
            "Fatal gpu: Stopped: not modelled: a byte of the GPU's local memory\n\
             Debug gpu: hardware thread 1 at pc 0x8000000000037e64, offset 0x1234, real address \
             0x28080001234, EA 0x80000000e0304234",
        ),
        (
            GpuWindow::Registers,
            0x280_0000_0000,
            None,
            DeviceMmioCause::Unmodelled,
            "Fatal gpu: Stopped: not modelled: a GPU register\n\
             Debug gpu: hardware thread 1, offset 0x1234, real address 0x28000001234, EA \
             0x80000000e0304234",
        ),
        (
            GpuWindow::Registers,
            0x280_0000_0000,
            None,
            DeviceMmioCause::Refused,
            "Fatal gpu: Stopped: not modelled: this form of access to a GPU register\n\
             Debug gpu: hardware thread 1, offset 0x1234, real address 0x28000001234, EA \
             0x80000000e0304234",
        ),
    ];
    for (window, base, pc, cause, expected) in cases {
        let stop = KernelRunStop::Gpu(GpuAccess {
            cause,
            thread: 1,
            pc,
            window,
            offset: 0x1234,
            real: base + 0x1234,
            ea: 0x8000_0000_E030_4234,
        });
        assert_eq!(stop_text(&stop), expected, "{window:?} {cause:?}");
    }
}

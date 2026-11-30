//! A census stop at an access that a register word's model refuses names
//! the refusal, not a missing model.

use super::*;

#[test]
fn a_refused_device_mmio_stop_names_the_register_words_refusal() {
    let access = DeviceMmioAccess {
        cause: DeviceMmioCause::Refused,
        ..census_access(Some(0x8000_0000_0024_38DC))
    };
    assert_eq!(
        stop_text(&KernelRunStop::DeviceMmio(access)),
        "an access to the MMIO of bus 1 device 1 region 0x3810000 (slot 2) at bus address \
         0x3810000, real address 0x24003810000 and EA 0x8000000100011000 by hardware thread 1 \
         at pc 0x80000000002438dc, which the model of a register word refuses"
    );
}

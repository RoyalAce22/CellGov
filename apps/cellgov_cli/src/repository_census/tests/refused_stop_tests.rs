//! A census stop at an access that a register word's model refuses names
//! the access as the case that has no model, not the register.

use super::*;

#[test]
fn a_refused_device_mmio_stop_names_the_register_words_refusal() {
    let access = DeviceMmioAccess {
        cause: DeviceMmioCause::Refused,
        ..census_access(Some(0x8000_0000_0024_38DC))
    };
    assert_eq!(
        stop_text(&KernelRunStop::DeviceMmio(access)),
        "Fatal mmio: Stopped: not modelled: this form of access to a device register\n\
         Debug mmio: hardware thread 1 at pc 0x80000000002438dc, bus 1 device 1, bus address \
         0x3810000 in region 0x3810000 (slot 2), real address 0x24003810000, EA 0x8000000100011000"
    );
}

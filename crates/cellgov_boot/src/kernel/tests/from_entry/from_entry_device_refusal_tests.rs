//! The run names a refused access to a modelled register word as a
//! refusal, for a load as for a store.

use super::*;

#[test]
fn a_load_of_usbcmd_by_an_instruction_that_is_not_its_reader_stops_as_refused() {
    // lwz r10: the program's instruction is no reader of USBCMD.
    let (stop, expected) = run_at_usbcmd(32 << 26);
    let KernelRunStop::DeviceMmio(access) = stop else {
        panic!("the run stops at {stop:?}");
    };
    assert_eq!(access.cause, DeviceMmioCause::Refused);
    assert_eq!(KernelRunStop::DeviceMmio(access), expected);
}

use super::hypercall_real_mode_switch_tests::{msr_stub, mtmsrd, ori, site, SC};
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_FP;

/// `mfmsr rt`.
///
/// [PPC-Book3 p:119 s:Appendix G] `mfmsr` is an X-form word with primary opcode 31 and extended opcode 83.
fn mfmsr(rt: u8) -> u32 {
    (31 << 26) | (u32::from(rt) << 21) | (83 << 1)
}

/// No descriptor names the stub, so no function reaches it and r2 keeps
/// the value that the stub builds.
///
/// [PPC-Book3 p:23 s:3.4] `mfmsr` places the MSR into RT.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_outside_every_function_keeps_the_msr_bits_that_r2_holds() {
    let stub = || msr_stub(&[mfmsr(2), ori(2, MSR_FP)], mtmsrd(2, false));
    assert_eq!(site(76, stub()), [(SC, Some(75))]);
}

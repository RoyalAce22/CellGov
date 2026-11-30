use super::hypercall_entry_tests::{code, ordinals, pointers, word};
use super::hypercall_real_mode_switch_tests::mtmsrd;
use super::hypercall_tests::{li, NOP};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_SC_1;
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_IR;

/// The address of the stub above 4 GiB: `li r5,MSR_IR; mtmsrd r5,0; b .`.
const STUB: u64 = 0x1_0000_6000;

/// The address of the window below 4 GiB: `li r11,75; nop; nop; sc`.
const WINDOW: u64 = 0x6000;

/// The window's `sc`.
const SC: u64 = WINDOW + 12;

/// The address of a window that no path enters: `li r11,77; sc`.
const QUIET: u64 = 0x5100;

/// `b .`: a branch to itself.
fn spin() -> u32 {
    word(PpuInstruction::B {
        offset: 0,
        aa: false,
        link: false,
    })
}

/// The `mtmsrd` at `STUB + 4` sets MSR\[SF\] to 0 and keeps MSR\[IR\]
/// set. So the next word comes from the low-order 32 bits of `STUB + 8`:
/// the second `nop` of the window. That word is an entry, so the
/// window's `sc` is unresolved. The `sc` at
/// [`QUIET`] keeps r11 = 77.
///
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and MSR\[SF\] to RS bit 0 | RS bit 1.
/// [PPC-Book1 p:15 s:1.12] A change from 64-bit mode to 32-bit mode sets the high-order 32 bits of the next instruction address to 0.
#[test]
fn an_mtmsrd_above_4_gib_that_clears_sf_enters_the_low_word_of_its_next_address() {
    let stub = code(
        STUB,
        &[
            li(5, i16::try_from(MSR_IR).expect("a low MSR bit")),
            mtmsrd(5, false),
            spin(),
        ],
    );
    let window = code(WINDOW, &[li(11, 75), NOP, NOP, PPC_SC_1]);
    let quiet = code(QUIET, &[li(11, 77), PPC_SC_1]);
    let mut sites = ordinals(0, &[stub, window, quiet, pointers(&[STUB, WINDOW])]);
    sites.sort_unstable();
    assert_eq!(sites, [(QUIET + 4, Some(77)), (SC, None)]);
}

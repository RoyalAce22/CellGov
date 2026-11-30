use super::hypercall_ctr_decrement_tests::VECTOR;
use super::hypercall_entry_tests::{code, ordinals, word, Segment};
use super::hypercall_real_mode_switch_tests::{mtmsrd, ori, shift_left};
use super::hypercall_tests::{li, KERNEL, NOP};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::{PPC_BLR, PPC_SC_1};

/// The kernel address of the window `li r11,75; nop; sc; blr`.
const WINDOW: u64 = KERNEL + 0x3000;

/// The window's `sc`.
const SC: u64 = WINDOW + 8;

/// The kernel address of a window that no path enters: `li r11,77; sc`.
const QUIET: u64 = KERNEL + 0x4000;

fn bctr() -> u32 {
    word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: false,
    })
}

/// A stub at [`VECTOR`], where control enters in real mode. It runs
/// `mtmsrd` of 0, which clears MSR\[SF\] and MSR bit 1, then builds
/// 0x0000_0001_0000_3004 in r3 and runs `mtctr r3; bctr`.
fn vector() -> Segment {
    code(
        VECTOR,
        &[
            li(5, 0),
            mtmsrd(5, false),
            li(3, 1),
            shift_left(3, 32),
            ori(3, 0x3004),
            word(PpuInstruction::Mtctr { rs: 3 }),
            bctr(),
        ],
    )
}

/// The sites, with the vector's `bctr`.
fn sites() -> Vec<(u64, Option<u16>)> {
    let window = code(WINDOW, &[li(11, 75), NOP, PPC_SC_1, PPC_BLR]);
    let quiet = code(QUIET, &[li(11, 77), PPC_SC_1]);
    let mut sites = ordinals(0, &[vector(), window, quiet]);
    sites.sort_unstable();
    sites
}

/// With MSR\[SF\] at 0, the real-mode `bctr` takes the low word 0x3004 of
/// its target, and real mode then fetches the window's `nop`, whose real
/// address that is. No segment holds 0x3004 itself, and the target's own
/// real address holds no word. So the `nop` is an entry and the window's
/// `sc` is unresolved. The `sc` at [`QUIET`] keeps r11 = 77.
///
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[SF\] to RS bit 0 | RS bit 1.
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_real_mode_bcctr_with_sf_at_0_enters_the_real_alias_of_the_low_word_of_its_target() {
    assert_eq!(sites(), [(SC, None), (QUIET + 4, Some(77))]);
}

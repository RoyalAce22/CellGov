use super::hypercall_entry_tests::{code, ordinals, word};
use super::hypercall_tests::{li, KERNEL, NOP};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_SC_1;

/// The low word at the real address 0xFFFF_FFF8, where the ELF entry
/// puts control in real mode.
const LOW_TOP: u64 = 0xFFFF_FFF8;

fn b(offset: i32) -> u32 {
    word(PpuInstruction::B {
        offset,
        aa: false,
        link: false,
    })
}

/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_real_mode_wrap_to_real_0_held_only_at_its_kernel_form_resolves_the_low_load() {
    let low = |number: i16| code(LOW_TOP, &[NOP, li(11, number)]);
    let kernel = || code(KERNEL, &[PPC_SC_1]);
    assert_eq!(
        ordinals(LOW_TOP, &[low(77), kernel()]),
        [(KERNEL, Some(77))]
    );
    assert_eq!(ordinals(LOW_TOP, &[low(5), kernel()]), [(KERNEL, Some(5))]);
}

/// [PPC-Book1 p:24 s:2.4] `b` reaches CIA + EXTS(displacement) when AA = 0.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_real_mode_relative_branch_to_a_word_held_only_at_its_kernel_form_resolves_the_load() {
    let low = |number: i16| code(0x2000, &[li(11, number), b(0x1000 - 4)]);
    let kernel = || code(KERNEL | 0x3000, &[PPC_SC_1]);
    assert_eq!(
        ordinals(0x2000, &[low(77), kernel()]),
        [(KERNEL | 0x3000, Some(77))]
    );
    assert_eq!(
        ordinals(0x2000, &[low(5), kernel()]),
        [(KERNEL | 0x3000, Some(5))]
    );
}

/// [PPC-Book1 p:24 s:2.4] `b` with LK = 0 always branches, so no path falls through it.
#[test]
fn a_word_before_the_site_that_does_not_fall_through_leaves_the_real_mode_load() {
    let low = code(LOW_TOP, &[NOP, li(11, 77)]);
    let kernel = code(KERNEL - 4, &[b(0), PPC_SC_1]);
    assert_eq!(ordinals(LOW_TOP, &[low, kernel]), [(KERNEL, Some(77))]);
}

/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_word_that_runs_in_real_mode_only_by_a_step_to_another_form_falls_through_in_real_mode() {
    // The `nop` runs in real mode only through the wrapped predecessor.
    // Its next word exists only at the low form.
    let low = code(LOW_TOP, &[NOP, li(11, 77)]);
    let kernel = code(KERNEL, &[NOP]);
    let site = code(4, &[PPC_SC_1]);
    assert_eq!(ordinals(LOW_TOP, &[low, kernel, site]), [(4, Some(77))]);
}

/// [PPC-Book1 p:24 s:2.4] `b` sets NIA to its target in all cases, so no path falls through it.
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
#[test]
fn a_load_before_a_word_that_does_not_fall_through_is_no_path_to_the_site() {
    let low = code(LOW_TOP, &[li(11, 77), NOP]);
    let kernel = code(KERNEL - 8, &[li(11, 5), b(0), PPC_SC_1]);
    assert_eq!(ordinals(LOW_TOP, &[low, kernel]), [(KERNEL, Some(77))]);
}

/// [PPC-Book1 p:24 s:2.4] `b` sets NIA to its target in all cases, so no path falls through it.
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
#[test]
fn a_site_after_words_that_do_not_fall_through_resolves_no_load() {
    // Neither form of real address `0xFFFF_FFFC` has a reachable path that
    // falls through to the `sc` with r11 set.
    let entry = 0x10_0000;
    let segments = [
        code(entry, &[b(0)]),
        code(LOW_TOP, &[b(0), NOP]),
        code(KERNEL | LOW_TOP, &[li(11, 9), b(0)]),
        code(0, &[PPC_SC_1]),
    ];
    assert_eq!(ordinals(entry, &segments), [(0, None)]);
}

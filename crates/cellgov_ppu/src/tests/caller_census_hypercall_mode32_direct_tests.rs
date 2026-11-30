use super::hypercall_entry_tests::{code, ordinals, word, Segment};
use super::hypercall_tests::{li, NOP};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_SC_1;

/// The address of the code below 4 GiB where each test starts.
const LOW: u64 = 0x10_0000;

/// The address of the stub at the top of the 32-bit address space.
const TOP: u64 = 0xFFFF_FF00;

/// The address of a window that no path enters: `li r11,77; sc`.
const QUIET: u64 = 0x30_0000;

/// `ba` to the address that the sign-extended `displacement` gives.
fn ba(displacement: i32) -> u32 {
    word(PpuInstruction::B {
        offset: displacement,
        aa: true,
        link: false,
    })
}

/// The sites of `segments` with the entry at [`LOW`], sorted.
fn sites(segments: &[Segment]) -> Vec<(u64, Option<u16>)> {
    let mut sites = ordinals(LOW, segments);
    sites.sort_unstable();
    sites
}

/// The `ba` at `LOW + 4` reaches 0xFFFF_FFFF_FFFF_FF04 in 64-bit mode and
/// 0xFFFF_FF04 in 32-bit mode. So the `sc` at 0xFFFF_FF04 can get
/// r11 = 5 from the `ba`, and it is unresolved.
///
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
#[test]
fn a_ba_below_4_gib_with_a_negative_displacement_reaches_the_low_word_of_its_target() {
    let low = code(LOW, &[li(11, 5), ba(-0xFC)]);
    let top = code(TOP, &[li(11, 7), PPC_SC_1]);
    let quiet = code(QUIET, &[li(11, 77), PPC_SC_1]);
    assert_eq!(
        sites(&[low, top, quiet]),
        [(QUIET + 4, Some(77)), (TOP + 4, None)]
    );
}

/// In 32-bit mode the `nop` at 0xFFFF_FFFC falls through to the `sc` at
/// 0, so that `sc` can get r11 = 5 as well as r11 = 7 from the `ba`.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address, and the effective address arithmetic wraps from 2^32 - 1 to 0.
#[test]
fn the_sc_at_0_takes_the_fall_through_of_the_word_at_0xffff_fffc() {
    let low = code(LOW, &[li(11, 7), ba(0)]);
    let top = code(0xFFFF_FFF8, &[li(11, 5), NOP]);
    let zero = code(0, &[PPC_SC_1]);
    let quiet = code(QUIET, &[li(11, 77), PPC_SC_1]);
    assert_eq!(
        sites(&[low, top, zero, quiet]),
        [(0, None), (QUIET + 4, Some(77))]
    );
}

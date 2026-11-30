use super::hypercall_entry_tests::{code, ordinals, pointers, word};
use super::hypercall_real_mode_switch_tests::{lis_sf, mtmsrd, ori, window, SC};
use super::hypercall_tests::{li, NOP};
use super::*;
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_IR;

/// A word above 4 GiB whose low-order 32 bits are [`LOW`].
const HIGH: u64 = 0x1_0000_6000;

/// The segment of the `mtmsrd` that the 32-bit switch enters.
const LOW: u64 = 0x6000;

/// The window's site when a stub at [`HIGH`] runs `before`, then
/// `mtmsrd r5`, and a stub at [`LOW`] reaches `mtmsrd r6` at word 3 by
/// fall-throughs with MSR\[IR\] at 1 in r6.
///
/// Word 3 of the low stub is the word that the high `mtmsrd` enters with
/// SF = 0. The word after it branches to the real address of the path past
/// the window's `blr`.
fn site(before: &[u32]) -> Vec<(u64, Option<u16>)> {
    let ir = i16::try_from(MSR_IR).expect("a low MSR bit");
    let mut high = before.to_vec();
    high.push(mtmsrd(5, false));
    let ba_past = word(PpuInstruction::B {
        offset: 0x3010,
        aa: true,
        link: false,
    });
    let low = [li(6, ir), NOP, NOP, mtmsrd(6, false), ba_past];
    ordinals(
        0,
        &[
            code(HIGH, &high),
            code(LOW, &low),
            window(76),
            pointers(&[HIGH, LOW]),
        ],
    )
}

/// On the path from the high `mtmsrd`, r6 holds 0, so the low `mtmsrd`
/// clears MSR\[IR\] and the next word runs in real mode. With SF = 1 in r5,
/// the high `mtmsrd` fetches its own next word, and only the fall-through
/// reaches the low `mtmsrd`.
///
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and MSR\[SF\] to RS bit 0 | RS bit 1.
/// [PPC-Book1 p:15 s:1.12] A change from 64-bit mode to 32-bit mode sets the high-order 32 bits of the next instruction address to 0.
#[test]
fn an_msr_write_that_a_32_bit_switch_enters_puts_its_successor_in_real_mode() {
    let ir = i16::try_from(MSR_IR).expect("a low MSR bit");
    assert_eq!(site(&[li(5, ir), li(6, 0)]), [(SC, None)]);
    assert_eq!(
        site(&[lis_sf(5), ori(5, MSR_IR), li(6, 0)]),
        [(SC, Some(75))]
    );
}

use super::hypercall_ctr_decrement_tests::{quiet, window, QUIET_SC, SC, VECTOR};
use super::hypercall_entry_tests::{code, ordinals, pointers, word, Segment};
use super::hypercall_real_mode_switch_tests::{ori, shift_left};
use super::hypercall_tests::li;
use super::*;

/// The address of low code that only a real-mode branch to the real
/// alias of a high address reaches: `li r4,0x1000` at [`LOW`], then
/// `mtctr r4; bctr`.
///
/// The `mtctr r4` is at 0x1_7000. A load of 1, 2, 4 or 8 bytes of the
/// fixture's file bytes gives no value with that address, so only the
/// vector's `bctr` names it.
const LOW: u64 = 0x1_6FFC;

/// The address of the `mtctr r4` after [`LOW`].
const MTCTR: u64 = LOW + 4;

fn bctr() -> u32 {
    word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: false,
    })
}

/// A stub at [`VECTOR`], where control enters in real mode, that builds
/// 0x1_0000_0000 | `low` in r3 and runs `mtctr r3; bctr`. The `bctr`
/// reaches only that constant, so the scan closes it.
///
/// No segment holds the constant, because bit 32 of it is set. Its
/// low-order 32 bits are `low`, which is the address of a word of the low
/// code when `low` is [`LOW`] or [`MTCTR`].
fn vector(low: u64) -> Segment {
    code(
        VECTOR,
        &[
            li(3, 1),
            shift_left(3, 32),
            word(PpuInstruction::Oris {
                ra: 3,
                rs: 3,
                imm: u16::try_from(low >> 16).expect("a low address"),
            }),
            ori(3, low & 0xFFFF),
            word(PpuInstruction::Mtctr { rs: 3 }),
            bctr(),
        ],
    )
}

/// The sites, with the vector's `bctr` to the high address whose
/// low-order 32 bits are `low`.
///
/// A code pointer names [`LOW`], so a path falls through it into
/// `mtctr r4` with r4 = 0x1000. The 32-bit file word 0x3004 names the
/// window's `nop` at its real address. Only an indirect branch in real
/// mode whose target the bound does not hold enters that `nop`.
fn sites(low: u64) -> Vec<(u64, Option<u16>)> {
    let low_code = code(
        LOW,
        &[li(4, 0x1000), word(PpuInstruction::Mtctr { rs: 4 }), bctr()],
    );
    ordinals(
        0,
        &[
            vector(low),
            low_code,
            window(&[]),
            quiet(),
            pointers(&[LOW, 0x3004]),
        ],
    )
}

/// The vector's closed `bctr` in real mode has the target 0x1_0001_7000,
/// and with MSR\[SF\] at 0 it enters the `mtctr r4` at its low-order 32
/// bits 0x1_7000 with the r4 of the interrupt. No segment holds the
/// target itself, and the target's own real address holds no word. The
/// scan does not know that r4. So the low `bctr` can reach any named
/// address in real mode, and the window's `nop` is an entry. When control
/// enters at [`LOW`], the low code loads r4 itself, so its `bctr` reaches
/// only 0x1000 and the window keeps r11 = 75.
///
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00, and `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
/// [PPC-Book3 p:62 s:5.4] An interrupt sets MSR bits IR and DR to 0 and MSR bit SF to 1.
#[test]
fn a_closed_real_mode_bcctr_enters_the_real_alias_of_the_low_word_of_its_target_with_unknown_registers(
) {
    assert_eq!(sites(MTCTR), [(SC, None), (QUIET_SC, Some(77))]);
    assert_eq!(sites(LOW), [(SC, Some(75)), (QUIET_SC, Some(77))]);
}

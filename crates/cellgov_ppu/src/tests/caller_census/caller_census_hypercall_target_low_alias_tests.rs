use super::hypercall_ctr_decrement_tests::{quiet, window, QUIET_SC, SC, VECTOR};
use super::hypercall_entry_tests::{code, ordinals, pointers, word, Segment};
use super::hypercall_real_mode_switch_tests::{ori, shift_left};
use super::hypercall_tests::li;
use super::*;

/// Start of the low stub, one instruction before its `mtctr r4`.
///
/// The `mtctr r4` is at 0x1_7000. A load of 1, 2, 4 or 8 bytes of the
/// fixture's file bytes gives no value with that address, so only the
/// vector's `bctr` names it.
const LOW: u64 = 0x1_6FFC;

const MTCTR: u64 = LOW + 4;

fn bctr() -> u32 {
    word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: false,
    })
}

/// The vector branches to a constant that no segment holds. Its low 32 bits can still name a word of the low stub.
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

/// The code pointer enters the low stub before r4 is set. The file word 0x3004 names the real address of the window's `nop`.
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

/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00, and `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
/// [PPC-Book3 p:62 s:5.4] An interrupt sets MSR bits IR and DR to 0 and MSR bit SF to 1.
#[test]
fn a_closed_real_mode_bcctr_enters_the_real_alias_of_the_low_word_of_its_target_with_unknown_registers(
) {
    // Entry at `mtctr r4` uses the interrupt's unknown r4. Entry one word earlier loads 0x1000 into r4.
    assert_eq!(sites(MTCTR), [(SC, None), (QUIET_SC, Some(77))]);
    assert_eq!(sites(LOW), [(SC, Some(75)), (QUIET_SC, Some(77))]);
}

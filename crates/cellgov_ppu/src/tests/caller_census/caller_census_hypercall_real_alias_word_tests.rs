use super::hypercall_ctr_decrement_tests::VECTOR;
use super::hypercall_entry_tests::{code, data_bytes, ordinals, word, Segment};
use super::hypercall_real_mode_switch_tests::{window, PAST, SC};
use super::hypercall_tests::{li, KERNEL, NOP};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_SC_1;

/// A data segment that holds the 32-bit word `value` between two words of
/// all ones. No segment holds an address that a doubleword of it gives.
fn word_between(value: u32) -> Segment {
    let mut bytes = u32::MAX.to_be_bytes().to_vec();
    bytes.extend(value.to_be_bytes());
    bytes.extend(u32::MAX.to_be_bytes());
    data_bytes(KERNEL + 0x2_0000, bytes)
}

fn loaded_bctr(at: u64) -> Segment {
    code(
        at,
        &[
            word(PpuInstruction::Lwz {
                rt: 3,
                ra: 4,
                imm: 0,
            }),
            word(PpuInstruction::Mtctr { rs: 3 }),
            word(PpuInstruction::Bcctr {
                bo: 0b10100,
                bi: 0,
                link: false,
            }),
        ],
    )
}

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_real_mode_bctr_enters_the_word_at_the_real_address_of_a_32_bit_word() {
    // The loaded word names the path after `blr`, where r11 is set to 76.
    let without = [loaded_bctr(VECTOR), window(76)];
    assert_eq!(ordinals(0, &without), [(SC, Some(75))]);
    let segments = [
        loaded_bctr(VECTOR),
        window(76),
        word_between(u32::from(PAST)),
    ];
    assert_eq!(ordinals(0, &segments), [(SC, None)]);
}

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_real_mode_bctr_enters_the_word_that_a_32_bit_word_with_low_bits_set_names() {
    // `bctr` ignores the low two bits of the loaded address, so 0x3012 reaches 0x3010.
    let segments = [
        loaded_bctr(VECTOR),
        window(76),
        word_between(u32::from(PAST) + 2),
    ];
    assert_eq!(ordinals(0, &segments), [(SC, None)]);
}

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_virtual_mode_bctr_enters_the_word_that_the_low_half_of_a_doubleword_names() {
    // A 32-bit load of the low half of `KERNEL + 0x3004` supplies the
    // virtual window's `nop` address.
    let segments = [
        loaded_bctr(KERNEL + 0x5000),
        code(0x3000, &[li(11, 75), NOP, PPC_SC_1]),
        data_bytes(KERNEL + 0x2_0000, (KERNEL + 0x3004).to_be_bytes().to_vec()),
    ];
    assert_eq!(ordinals(0, &segments), [(0x3008, None)]);
}

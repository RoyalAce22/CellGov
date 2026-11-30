use super::*;
use cellgov_ps3_abi::hw::ppc_isa::{PPC_BLR, PPC_NOP};

/// The kernel form of a real address: EA bit 0 set.
const KERNEL: u64 = 0x8000_0000_0000_0000;

/// The address of the 32-bit `mtmsr` in the low segment.
const SWITCH: u64 = 0x1000;

/// `mtmsr r3` with L = 0.
///
/// [PPC-Book3 p:91 s:8.3] `mtmsr` is primary opcode 31 with extended opcode 146, RS in bits 6:10 and L in bit 15.
const MTMSR_R3: u32 = (31 << 26) | (3 << 21) | (146 << 1);

/// `b` to CIA + `offset`.
///
/// [PPC-Book1 p:24 s:2.4] `b` is primary opcode 18 with LI in bits 6:29, AA in bit 30 and LK in bit 31.
fn b(offset: i32) -> u32 {
    (18 << 26) | ((offset as u32) & 0x03FF_FFFC)
}

/// A bound whose one 32-bit switch is the word at [`SWITCH`].
fn switch_bound() -> IndirectBound {
    IndirectBound {
        mode32_switches: BTreeSet::from([SWITCH]),
        ..IndirectBound::default()
    }
}

fn code_of(segments: &[(u64, &[u32])]) -> Code {
    Code::new(
        segments
            .iter()
            .map(|&(vaddr, words)| CodeSegment {
                vaddr,
                words: words.to_vec(),
            })
            .collect(),
    )
}

/// The `mtmsr` at 0x1000 keeps 32-bit mode and can clear MSR\[IR\]. Its
/// next word runs at the real address 0x1004, which only the kernel form
/// holds, and that word is a `bclr`.
///
/// [PPC-Book3 p:91 s:8.3] `mtmsr` with L = 0 sets MSR\[IR\] from RS and does not alter the high-order 32 bits of the MSR.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_32_bit_fall_through_to_a_bclr_held_only_at_another_form_is_a_32_bit_branch() {
    let other_form = code_of(&[(SWITCH, &[MTMSR_R3]), (KERNEL | (SWITCH + 4), &[PPC_BLR])]);
    let no_branch = code_of(&[(SWITCH, &[MTMSR_R3]), (KERNEL | (SWITCH + 4), &[PPC_NOP])]);
    assert!(branches_in_mode32(&other_form, &switch_bound()));
    assert!(!branches_in_mode32(&no_branch, &switch_bound()));
}

/// The `b` after the `mtmsr` goes to the real address 0x100C in real
/// mode, which only the kernel form holds, and that word is a `bclr`.
///
/// [PPC-Book1 p:24 s:2.4] A relative branch target is CIA + EXTS(LI || 0b00).
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_32_bit_relative_branch_to_a_bclr_held_only_at_another_form_is_a_32_bit_branch() {
    let other_form = code_of(&[
        (SWITCH, &[MTMSR_R3, b(8)]),
        (KERNEL | (SWITCH + 0xC), &[PPC_BLR]),
    ]);
    let no_branch = code_of(&[
        (SWITCH, &[MTMSR_R3, b(8)]),
        (KERNEL | (SWITCH + 0xC), &[PPC_NOP]),
    ]);
    assert!(branches_in_mode32(&other_form, &switch_bound()));
    assert!(!branches_in_mode32(&no_branch, &switch_bound()));
}

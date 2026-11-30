use super::srr_carry_tests::lost_r3;
use super::tests::{at, pointer, word};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_NOP;

/// The address of the stub at the top of the 32-bit address space.
const TOP: u64 = 0xFFFF_FF00;

/// `ba` to [`TOP`]: the sign-extended displacement -0x100 gives
/// 0xFFFF_FFFF_FFFF_FF00 in 64-bit mode and [`TOP`] in 32-bit mode.
///
/// [PPC-Book1 p:24 s:2.4] `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1.
fn ba_top() -> u32 {
    word(PpuInstruction::B {
        offset: -0x100,
        aa: true,
        link: false,
    })
}

fn bctr() -> u32 {
    word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: false,
    })
}

/// The lost targets of an image with the code `low` at word 0, which a
/// code pointer names, and the code `top` at [`TOP`].
fn lost_targets(low: &[u32], top: &[u32]) -> BTreeSet<u64> {
    let code = Code::new(vec![
        CodeSegment {
            vaddr: at(0),
            words: low.to_vec(),
        },
        CodeSegment {
            vaddr: TOP,
            words: top.to_vec(),
        },
    ]);
    indirect_entries(&[], &[pointer()], &code)
        .expect("the code has no jump table")
        .lost_targets
}

/// The `ba` brings the lost CTR to the `bctr` at [`TOP`] in 32-bit mode.
///
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
#[test]
fn a_lost_ctr_reaches_a_bctr_at_the_low_word_of_a_branch_target() {
    let mut low = lost_r3().to_vec();
    low.extend([word(PpuInstruction::Mtctr { rs: 3 }), ba_top()]);
    assert_eq!(lost_targets(&low, &[bctr()]), BTreeSet::from([TOP]));
}

/// The `ba` brings the lost r3 to the `mtctr r3; bctr` at [`TOP`] in
/// 32-bit mode.
///
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
#[test]
fn a_lost_gpr_reaches_an_mtctr_at_the_low_word_of_a_branch_target() {
    let mut low = lost_r3().to_vec();
    low.push(ba_top());
    let top = [word(PpuInstruction::Mtctr { rs: 3 }), bctr()];
    assert_eq!(lost_targets(&low, &top), BTreeSet::from([TOP + 4]));
}

/// The `ba` brings the lost CTR to the `nop` at 0xFFFF_FFFC in 32-bit
/// mode, and that `nop` falls through to the `bctr` at 0.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address, and the effective address arithmetic wraps from 2^32 - 1 to 0.
#[test]
fn a_lost_ctr_falls_through_from_0xffff_fffc_to_a_bctr_at_0() {
    let mut low = lost_r3().to_vec();
    low.extend([
        word(PpuInstruction::Mtctr { rs: 3 }),
        word(PpuInstruction::B {
            offset: -4,
            aa: true,
            link: false,
        }),
    ]);
    let code = Code::new(vec![
        CodeSegment {
            vaddr: at(0),
            words: low,
        },
        CodeSegment {
            vaddr: 0xFFFF_FFFC,
            words: vec![PPC_NOP],
        },
        CodeSegment {
            vaddr: 0,
            words: vec![bctr()],
        },
    ]);
    let lost = indirect_entries(&[], &[pointer()], &code)
        .expect("the code has no jump table")
        .lost_targets;
    assert_eq!(lost, BTreeSet::from([0]));
}
